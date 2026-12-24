//! ScreenCaptureKit for screens and windows, and the virtual display of macOS for extra ones.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass};
use objc2_core_foundation::{CFRetained, CGPoint, CGSize};
use objc2_core_graphics::{
    CGBeginDisplayConfiguration, CGCompleteDisplayConfiguration, CGConfigureDisplayOrigin,
    CGConfigureOption, CGDirectDisplayID, CGDisplayBounds, CGDisplayConfigRef,
    CGDisplayCopyDisplayMode, CGDisplayIsBuiltin, CGDisplayMode, CGError, CGGetActiveDisplayList,
    CGMainDisplayID, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::{NSArray, NSError, NSObject, NSString};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCShareableContent, SCStream, SCStreamConfiguration,
    SCStreamDelegate, SCStreamOutput, SCStreamOutputType, SCWindow,
};

use super::extra::Extra;
use super::{AppWindow, Bgra, Display, Grab, ScreenError, ScreenSource};

/// `BGRA`, four letters in one number.
const FORMAT: u32 = u32::from_be_bytes(*b"BGRA");

fn active() -> Vec<CGDirectDisplayID> {
    let mut ids = [0; 16];
    let mut n = 0;
    // SAFETY: the list has room for the 16 screens asked for.
    if unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) } != CGError::Success {
        return Vec::new();
    }
    ids[..(n as usize).min(16)].to_vec()
}

pub fn displays() -> Vec<Display> {
    let main = CGMainDisplayID();
    active()
        .into_iter()
        .enumerate()
        .map(|(n, id)| {
            let r = CGDisplayBounds(id);
            Display {
                id: id.to_string(),
                name: if CGDisplayIsBuiltin(id) {
                    "Built-in screen".to_owned()
                } else {
                    format!("Screen {}", n + 1)
                },
                x: r.origin.x as i32,
                y: r.origin.y as i32,
                width: r.size.width as u32,
                height: r.size.height as u32,
                main: id == main,
            }
        })
        .collect()
}

/// How many points of the panel one point of the desktop has.
fn scale_of(id: CGDirectDisplayID) -> f64 {
    let wide = CGDisplayBounds(id).size.width;
    let mode = CGDisplayCopyDisplayMode(id);
    let real = CGDisplayMode::pixel_width(mode.as_deref()) as f64;
    if wide > 0.0 && real > 0.0 {
        real / wide
    } else {
        1.0
    }
}

struct Content(Retained<SCShareableContent>);

// SAFETY: the list never changes after it was made; it is only handed to the thread that waits.
unsafe impl Send for Content {}

/// Everything that can be shown. macOS answers on a thread of its own.
fn content() -> Result<Retained<SCShareableContent>, ScreenError> {
    if !CGPreflightScreenCaptureAccess() {
        // Asks the person the first time, later it only opens nothing.
        CGRequestScreenCaptureAccess();
        return Err(ScreenError::NoPermission);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let done = RcBlock::new(move |c: *mut SCShareableContent, _: *mut NSError| {
        // SAFETY: macOS gives a valid object or null.
        let c = unsafe { Retained::retain(c) };
        let _ = tx.send(c.map(Content));
    });
    // SAFETY: `done` is copied by macOS and lives until it was called.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, true, &done,
        )
    };
    rx.recv_timeout(Duration::from_secs(5))
        .ok()
        .flatten()
        .map(|c| c.0)
        .ok_or(ScreenError::NoPermission)
}

pub fn windows() -> Vec<AppWindow> {
    if !CGPreflightScreenCaptureAccess() {
        return Vec::new();
    }
    let Ok(c) = content() else { return Vec::new() };
    // SAFETY: only reads what the list holds.
    unsafe { c.windows() }
        .iter()
        .filter_map(|w| unsafe {
            // SAFETY: as above. Layer zero is where the windows of programs are.
            let title = w.title()?.to_string();
            let app = w.owningApplication()?.applicationName().to_string();
            let r = w.frame();
            (w.windowLayer() == 0
                && !title.is_empty()
                && r.size.width > 40.0
                && r.size.height > 40.0)
                .then(|| AppWindow {
                    id: w.windowID().to_string(),
                    title,
                    app,
                    x: r.origin.x as i32,
                    y: r.origin.y as i32,
                    width: r.size.width as u32,
                    height: r.size.height as u32,
                })
        })
        .collect()
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut AnyObject;
    fn AXUIElementCreateSystemWide() -> *mut AnyObject;
    fn AXUIElementCopyAttributeValue(
        of: *mut AnyObject,
        what: *const NSString,
        out: *mut *mut AnyObject,
    ) -> i32;
    fn AXUIElementSetAttributeValue(
        of: *mut AnyObject,
        what: *const NSString,
        to: *mut AnyObject,
    ) -> i32;
    fn AXValueCreate(kind: u32, from: *const std::ffi::c_void) -> *mut AnyObject;
    fn AXValueGetValue(of: *mut AnyObject, kind: u32, to: *mut std::ffi::c_void) -> bool;
    fn AXUIElementPerformAction(of: *mut AnyObject, what: *const NSString) -> i32;
}

/// What the system tells about all windows together.
pub fn everything() -> Option<Retained<AnyObject>> {
    // SAFETY: a "create" call without conditions, so the object is ours.
    unsafe { Retained::from_raw(AXUIElementCreateSystemWide()) }
}

/// One thing that a part of a window tells about itself.
pub fn attribute(of: &AnyObject, what: &str) -> Option<Retained<AnyObject>> {
    let mut out = std::ptr::null_mut();
    // SAFETY: both objects live through the call, `out` is a place for one pointer, and what a "copy"
    // call puts there is ours.
    unsafe {
        let r = AXUIElementCopyAttributeValue(
            std::ptr::from_ref(of).cast_mut(),
            &*NSString::from_str(what),
            &mut out,
        );
        Retained::from_raw(out).filter(|_| r == 0)
    }
}

/// What a program tells about itself.
pub fn app_part(pid: i32) -> Option<Retained<AnyObject>> {
    // SAFETY: a "create" call without conditions, so the object is ours.
    unsafe { Retained::from_raw(AXUIElementCreateApplication(pid)) }
}

/// The parts of a part, like its children.
pub fn list(of: &AnyObject, what: &str) -> Vec<Retained<AnyObject>> {
    let all = attribute(of, what).and_then(|v| v.downcast::<NSArray>().ok());
    all.map(|a| a.iter().collect()).unwrap_or_default()
}

/// Left, top, width and height on the desktop.
pub fn bounds(of: &AnyObject) -> Option<(f64, f64, f64, f64)> {
    let (at, size) = (attribute(of, "AXPosition")?, attribute(of, "AXSize")?);
    let (mut p, mut s) = (CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0));
    // SAFETY: 1 is a point and 2 a size, and each gets a place of its own kind.
    let ok = unsafe {
        AXValueGetValue(Retained::as_ptr(&at).cast_mut(), 1, (&raw mut p).cast())
            && AXValueGetValue(Retained::as_ptr(&size).cast_mut(), 2, (&raw mut s).cast())
    };
    ok.then_some((p.x, p.y, s.width, s.height))
}

/// Does what a click on it would do.
pub fn do_press(of: &AnyObject) -> bool {
    let what = NSString::from_str("AXPress");
    // SAFETY: both objects live through the call.
    unsafe { AXUIElementPerformAction(std::ptr::from_ref(of).cast_mut(), &*what) == 0 }
}

/// Moves a window. The Mac allows it together with pointer and keys.
pub fn move_window(id: &str, x: i32, y: i32, width: u32, height: u32) {
    let Ok(c) = content() else { return };
    // SAFETY: the objects come from "create" and "copy" calls, so each is ours and released by
    // `Retained`. Text and lists of Foundation are the same as those of CoreFoundation.
    unsafe {
        let all = c.windows();
        let Some(w) = all.iter().find(|w| w.windowID().to_string() == id) else {
            return;
        };
        let (Some(app), Some(title)) = (w.owningApplication(), w.title()) else {
            return;
        };
        let Some(app) = Retained::from_raw(AXUIElementCreateApplication(app.processID())) else {
            return;
        };
        let Some(list) = attribute(&app, "AXWindows") else {
            return;
        };
        let list: Retained<NSArray> = Retained::cast_unchecked(list);
        for one in &list {
            let name: Option<Retained<NSString>> =
                attribute(&one, "AXTitle").map(|t| Retained::cast_unchecked(t));
            if name.is_none_or(|n| *n != *title) {
                continue;
            }
            let at = CGPoint::new(f64::from(x), f64::from(y));
            let size = CGSize::new(f64::from(width), f64::from(height));
            // 1 is a point, 2 a size.
            for (what, kind, from) in [
                ("AXPosition", 1, (&raw const at).cast()),
                ("AXSize", 2, (&raw const size).cast()),
            ] {
                if let Some(v) = Retained::from_raw(AXValueCreate(kind, from)) {
                    AXUIElementSetAttributeValue(
                        Retained::as_ptr(&one).cast_mut(),
                        &*NSString::from_str(what),
                        Retained::as_ptr(&v).cast_mut(),
                    );
                }
            }
        }
    }
}

struct Picture(CFRetained<CVPixelBuffer>);

// SAFETY: Core Video buffers may be used from any thread, and only one holds it at a time.
unsafe impl Send for Picture {}

#[derive(Default)]
struct Got {
    picture: Option<Picture>,
    ended: Option<ScreenError>,
}

#[derive(Default)]
struct Inbox {
    got: Mutex<Got>,
    news: Condvar,
}

impl Inbox {
    fn change(&self, f: impl FnOnce(&mut Got)) {
        f(&mut self.got.lock().unwrap_or_else(|e| e.into_inner()));
        self.news.notify_all();
    }
}

define_class!(
    // SAFETY: NSObject has no rules for its subclasses, and this one has no `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "YfphScreenOutput"]
    #[ivars = Arc<Inbox>]
    struct Output;

    // SAFETY: NSObjectProtocol has no rules.
    unsafe impl NSObjectProtocol for Output {}

    // SAFETY: the method has the signature that the protocol asks for.
    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn picture(&self, _s: &SCStream, b: &CMSampleBuffer, t: SCStreamOutputType) {
            if t != SCStreamOutputType::Screen {
                return;
            }
            // Without a picture nothing changed.
            // SAFETY: `b` is valid while this method runs, and the picture is retained.
            if let Some(p) = unsafe { b.image_buffer() } {
                self.ivars().change(|g| g.picture = Some(Picture(p)));
            }
        }
    }

    // SAFETY: the method has the signature that the protocol asks for.
    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _s: &SCStream, e: &NSError) {
            let why = match e.code() {
                // The person said no, or took the permission back.
                -3801 => ScreenError::NoPermission,
                // The window or screen is not there any more.
                -3815 | -3816 | -3821 => ScreenError::Gone,
                _ => ScreenError::Failed(e.localizedDescription().to_string()),
            };
            self.ivars().change(|g| g.ended = Some(why));
        }
    }
);

impl Output {
    fn new(inbox: Arc<Inbox>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(inbox);
        // SAFETY: `init` of NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

struct Kit {
    stream: Retained<SCStream>,
    config: Retained<SCStreamConfiguration>,
    inbox: Arc<Inbox>,
    _output: Retained<Output>,
    window: Option<u32>,
    size: (usize, usize),
    looked: Instant,
}

/// The size of a window in points of the panel.
fn size_of_window(w: &SCWindow) -> (usize, usize) {
    // SAFETY: only reads the place.
    let r = unsafe { w.frame() };
    let (x, y) = (
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    );
    let on = active().into_iter().find(|d| {
        let b = CGDisplayBounds(*d);
        x >= b.origin.x
            && y >= b.origin.y
            && x < b.origin.x + b.size.width
            && y < b.origin.y + b.size.height
    });
    let s = scale_of(on.unwrap_or_else(|| CGMainDisplayID()));
    (
        (r.size.width * s).max(2.0) as usize,
        (r.size.height * s).max(2.0) as usize,
    )
}

fn find_window(id: u32) -> Result<Retained<SCWindow>, ScreenError> {
    // SAFETY: only reads the list.
    unsafe { content()?.windows() }
        .iter()
        .find(|w| unsafe { w.windowID() } == id)
        .ok_or(ScreenError::Gone)
}

pub fn open(s: &ScreenSource) -> Result<Box<dyn Grab>, ScreenError> {
    let (filter, size, window) = match s {
        ScreenSource::Display(id) => {
            let all = displays();
            let id: u32 = super::pick(&all, id)
                .and_then(|d| d.id.parse().ok())
                .ok_or(ScreenError::Gone)?;
            // SAFETY: only reads the list.
            let d: Retained<SCDisplay> = unsafe { content()?.displays() }
                .iter()
                .find(|d| unsafe { d.displayID() } == id)
                .ok_or(ScreenError::Gone)?;
            let r = CGDisplayBounds(id).size;
            let s = scale_of(id);
            // SAFETY: `d` is a screen from the list, and no window is left out.
            let f = unsafe {
                SCContentFilter::initWithDisplay_excludingWindows(
                    SCContentFilter::alloc(),
                    &d,
                    &NSArray::new(),
                )
            };
            (f, ((r.width * s) as usize, (r.height * s) as usize), None)
        }
        ScreenSource::Window(id) => {
            let id: u32 = id.parse().map_err(|_| ScreenError::Gone)?;
            let w = find_window(id)?;
            // SAFETY: `w` is a window from the list.
            let f = unsafe {
                SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &w)
            };
            (f, size_of_window(&w), Some(id))
        }
    };
    let inbox = Arc::new(Inbox::default());
    let output = Output::new(Arc::clone(&inbox));
    // SAFETY: plain settings of a new object, and objects that macOS retains.
    let (stream, config) = unsafe {
        let c = SCStreamConfiguration::new();
        c.setWidth(size.0);
        c.setHeight(size.1);
        c.setPixelFormat(FORMAT);
        c.setMinimumFrameInterval(CMTime::new(1, 60));
        c.setQueueDepth(4);
        c.setShowsCursor(true);
        let s = SCStream::initWithFilter_configuration_delegate(
            SCStream::alloc(),
            &filter,
            &c,
            Some(ProtocolObject::from_ref(&*output)),
        );
        s.addStreamOutput_type_sampleHandlerQueue_error(
            ProtocolObject::from_ref(&*output),
            SCStreamOutputType::Screen,
            Some(&DispatchQueue::new("yfph.screen", None)),
        )
        .map_err(|e| ScreenError::Failed(e.localizedDescription().to_string()))?;
        (s, c)
    };
    let begun = Arc::clone(&inbox);
    let done = RcBlock::new(move |e: *mut NSError| {
        // SAFETY: macOS gives a valid object or null.
        if let Some(e) = unsafe { e.as_ref() } {
            let why = if e.code() == -3801 {
                ScreenError::NoPermission
            } else {
                ScreenError::Failed(e.localizedDescription().to_string())
            };
            begun.change(|g| g.ended = Some(why));
        }
    });
    // SAFETY: `done` is copied by macOS and lives until it was called.
    unsafe { stream.startCaptureWithCompletionHandler(Some(&done)) };
    Ok(Box::new(Kit {
        stream,
        config,
        inbox,
        _output: output,
        window,
        size,
        looked: Instant::now(),
    }))
}

impl Kit {
    /// A window that was made bigger or smaller needs pictures of another size.
    fn follow(&mut self, id: u32) -> Result<(), ScreenError> {
        let now = size_of_window(&*find_window(id)?);
        if now != self.size {
            self.size = now;
            // SAFETY: plain settings; the stream reads them during the call.
            unsafe {
                self.config.setWidth(now.0);
                self.config.setHeight(now.1);
                self.stream
                    .updateConfiguration_completionHandler(&self.config, None);
            }
        }
        Ok(())
    }
}

impl Grab for Kit {
    fn next(
        &mut self,
        wait: Duration,
        take: &mut dyn FnMut(Bgra<'_>),
    ) -> Result<bool, ScreenError> {
        if self.looked.elapsed() > Duration::from_secs(1) {
            self.looked = Instant::now();
            if let Some(id) = self.window {
                self.follow(id)?;
            }
        }
        let got = {
            let g = self.inbox.got.lock().unwrap_or_else(|e| e.into_inner());
            let mut g = self
                .inbox
                .news
                .wait_timeout_while(g, wait, |g| g.picture.is_none() && g.ended.is_none())
                .unwrap_or_else(|e| e.into_inner())
                .0;
            if let Some(e) = g.ended.take() {
                return Err(e);
            }
            g.picture.take()
        };
        let Some(Picture(p)) = got else {
            return Ok(false);
        };
        let only_read = CVPixelBufferLockFlags::ReadOnly;
        // SAFETY: the memory is read only between lock and unlock, and is as long as said.
        unsafe {
            if CVPixelBufferLockBaseAddress(&p, only_read) != 0 {
                return Ok(false);
            }
            let (width, height) = (CVPixelBufferGetWidth(&p), CVPixelBufferGetHeight(&p));
            let stride = CVPixelBufferGetBytesPerRow(&p);
            let at = CVPixelBufferGetBaseAddress(&p);
            if !at.is_null() {
                take(Bgra {
                    width,
                    height,
                    stride,
                    data: std::slice::from_raw_parts(at.cast(), stride * height),
                });
            }
            CVPixelBufferUnlockBaseAddress(&p, only_read);
        }
        Ok(true)
    }
}

impl Drop for Kit {
    fn drop(&mut self) {
        // SAFETY: stopping twice only gives an error that nobody reads.
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) };
    }
}

/// The virtual display. It is there as long as this object.
struct Virtual(#[allow(dead_code)] Retained<AnyObject>);

// SAFETY: the object is only kept and released, which any thread may do.
unsafe impl Send for Virtual {}

/// Moves a screen on the desktop, until it goes away.
fn set_place(id: CGDirectDisplayID, x: i32, y: i32) {
    let mut c: CGDisplayConfigRef = std::ptr::null_mut();
    // SAFETY: `c` is only used when the first call made it, and the last one ends it.
    unsafe {
        if CGBeginDisplayConfiguration(&mut c) == CGError::Success {
            CGConfigureDisplayOrigin(c, id, x, y);
            CGCompleteDisplayConfiguration(c, CGConfigureOption::ForSession);
        }
    }
}

/// Adds a screen. macOS has no official way, so every step looks whether it is there.
pub fn extra(width: u32, height: u32) -> Option<Extra> {
    let class = |n: &std::ffi::CStr| AnyClass::get(n);
    let (descriptor, settings, mode, display) = (
        class(c"CGVirtualDisplayDescriptor")?,
        class(c"CGVirtualDisplaySettings")?,
        class(c"CGVirtualDisplayMode")?,
        class(c"CGVirtualDisplay")?,
    );
    // Phones have fine panels, so everything would be tiny without doubling.
    let fine = width.max(height) > 1_600;
    let part = if fine { 2 } else { 1 };
    let before = active();
    let others = displays();
    // SAFETY: these classes and methods are the ones that browsers and streaming programs use;
    // the arguments have the sizes that the methods declare, and results are checked.
    let (made, id) = unsafe {
        let d: Retained<AnyObject> = msg_send![descriptor, new];
        let queue = DispatchQueue::new("yfph.extra", None);
        let _: () = msg_send![&*d, setQueue: &*queue];
        let _: () = msg_send![&*d, setName: &*NSString::from_str("yfph")];
        let _: () = msg_send![&*d, setMaxPixelsWide: width];
        let _: () = msg_send![&*d, setMaxPixelsHigh: height];
        let _: () = msg_send![&*d, setSizeInMillimeters: CGSize::new(
            f64::from(width) * 25.4 / 220.0,
            f64::from(height) * 25.4 / 220.0,
        )];
        let _: () = msg_send![&*d, setRedPrimary: CGPoint::new(0.6797, 0.3203)];
        let _: () = msg_send![&*d, setGreenPrimary: CGPoint::new(0.2559, 0.6983)];
        let _: () = msg_send![&*d, setBluePrimary: CGPoint::new(0.1494, 0.0557)];
        let _: () = msg_send![&*d, setWhitePoint: CGPoint::new(0.3125, 0.3291)];
        let _: () = msg_send![&*d, setVendorID: 0x7966u32];
        let _: () = msg_send![&*d, setProductID: 0x7068u32];
        let _: () = msg_send![&*d, setSerialNum: 1u32];
        let v: *mut AnyObject = msg_send![display, alloc];
        let v: *mut AnyObject = msg_send![v, initWithDescriptor: &*d];
        let v = Retained::from_raw(v)?;
        let m: *mut AnyObject = msg_send![mode, alloc];
        let m: *mut AnyObject = msg_send![
            m,
            initWithWidth: width / part,
            height: height / part,
            refreshRate: 60.0f64,
        ];
        let m = Retained::from_raw(m)?;
        let s: Retained<AnyObject> = msg_send![settings, new];
        let _: () = msg_send![&*s, setHiDPI: u32::from(fine)];
        let _: () = msg_send![&*s, setModes: &*NSArray::from_retained_slice(&[m])];
        let ok: bool = msg_send![&*v, applySettings: &*s];
        if !ok {
            return None;
        }
        let id: u32 = msg_send![&*v, displayID];
        (v, id)
    };
    for _ in 0..50 {
        if active().contains(&id) && !before.contains(&id) {
            return Some(Extra {
                source: ScreenSource::Display(id.to_string()),
                others,
                size: (width / part, height / part),
                put: Arc::new(move |x, y| set_place(id, x, y)),
                keep: Box::new(Virtual(made)),
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

//! An event tap sees everything before any program does, and can keep it. It needs the same yes
//! under Accessibility as moving the pointer does.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use yfph_core::model::MouseButton;

use super::{Capture, Got, Side};
use crate::input::keymap::HID_KEYMAP;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    at: Point,
    size: Point,
}

type Callback = extern "C" fn(*mut c_void, u32, *mut c_void, *mut c_void) -> *mut c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        mask: u64,
        f: Callback,
        user: *mut c_void,
    ) -> *mut c_void;
    fn CGEventTapEnable(tap: *mut c_void, on: bool);
    fn CGEventGetLocation(e: *mut c_void) -> Point;
    fn CGEventGetIntegerValueField(e: *mut c_void, field: u32) -> i64;
    fn CGEventGetFlags(e: *mut c_void) -> u64;
    fn CGEventKeyboardGetUnicodeString(e: *mut c_void, most: usize, n: *mut usize, out: *mut u16);
    fn CGAssociateMouseAndMouseCursorPosition(on: i32) -> i32;
    fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(id: u32) -> Rect;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    static kCFRunLoopCommonModes: *const c_void;
    fn CFMachPortCreateRunLoopSource(a: *const c_void, p: *mut c_void, order: isize)
        -> *mut c_void;
    fn CFMachPortInvalidate(p: *mut c_void);
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopAddSource(l: *mut c_void, s: *mut c_void, mode: *const c_void);
    fn CFRunLoopRun();
    fn CFRunLoopStop(l: *mut c_void);
    fn CFRelease(o: *const c_void);
}

// Kinds of events and their fields, as in CGEventTypes.h.
const LEFT_DOWN: u32 = 1;
const LEFT_UP: u32 = 2;
const RIGHT_DOWN: u32 = 3;
const RIGHT_UP: u32 = 4;
const MOVED: u32 = 5;
const LEFT_DRAG: u32 = 6;
const RIGHT_DRAG: u32 = 7;
const KEY_DOWN: u32 = 10;
const KEY_UP: u32 = 11;
const FLAGS: u32 = 12;
const WHEEL: u32 = 22;
const OTHER_DOWN: u32 = 25;
const OTHER_UP: u32 = 26;
const OTHER_DRAG: u32 = 27;
const OFF_TIMEOUT: u32 = 0xFFFF_FFFE;
const OFF_INPUT: u32 = 0xFFFF_FFFF;

const FIELD_DX: u32 = 4;
const FIELD_DY: u32 = 5;
const FIELD_KEY: u32 = 9;
const FIELD_FROM: u32 = 41;
const FIELD_WHEEL_Y: u32 = 96;
const FIELD_WHEEL_X: u32 = 97;

struct Ear {
    got: Sender<Got>,
    grabbed: AtomicBool,
    tap: AtomicPtr<c_void>,
    me: i64,
}

/// The left and right side of the whole desktop, its top and its height.
fn desktop() -> (f64, f64, f64, f64) {
    let mut ids = [0u32; 16];
    let mut n = 0;
    // SAFETY: the list has room for the 16 screens asked for.
    unsafe { CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) };
    let (mut l, mut r, mut t, mut b) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for id in &ids[..(n as usize).min(16)] {
        // SAFETY: the id is from the list above.
        let d = unsafe { CGDisplayBounds(*id) };
        l = l.min(d.at.x);
        r = r.max(d.at.x + d.size.x);
        t = t.min(d.at.y);
        b = b.max(d.at.y + d.size.y);
    }
    (l, r, t, (b - t).max(1.0))
}

/// Shift, Ctrl and the others only tell that the set of them changed.
fn is_down(key: u16, flags: u64) -> Option<bool> {
    let bit = match key {
        0x3B => 0x1,
        0x38 => 0x2,
        0x3C => 0x4,
        0x37 => 0x8,
        0x36 => 0x10,
        0x3A => 0x20,
        0x3D => 0x40,
        0x3E => 0x2000,
        _ => return None,
    };
    Some(flags & bit != 0)
}

extern "C" fn heard(_: *mut c_void, kind: u32, e: *mut c_void, user: *mut c_void) -> *mut c_void {
    // SAFETY: `user` is the Ear, which the thread of this loop holds as long as the tap lives.
    let ear = unsafe { &*user.cast::<Ear>() };
    if kind == OFF_TIMEOUT || kind == OFF_INPUT {
        // SAFETY: the tap was set before the loop began.
        unsafe { CGEventTapEnable(ear.tap.load(Ordering::Relaxed), true) };
        return e;
    }
    // SAFETY: `e` is a live event during this call.
    let n = |f: u32| unsafe { CGEventGetIntegerValueField(e, f) };
    // What yfph itself moves here, as for the touchpad of a phone, stays here.
    if n(FIELD_FROM) == ear.me {
        return e;
    }
    let grabbed = ear.grabbed.load(Ordering::Relaxed);
    let button = |b, down| Some(Got::Button { b, down });
    let code = |k: u16| HID_KEYMAP.iter().find(|m| m.mac_code == k).map(|m| m.hid);
    let got = match kind {
        MOVED | LEFT_DRAG | RIGHT_DRAG | OTHER_DRAG => {
            let (dx, dy) = (n(FIELD_DX) as f32, n(FIELD_DY) as f32);
            let out = (!grabbed)
                .then(|| {
                    // SAFETY: as above.
                    let at = unsafe { CGEventGetLocation(e) };
                    let (l, r, t, h) = desktop();
                    let side = if at.x <= l + 1.0 && dx < 0.0 {
                        Side::Left
                    } else if at.x >= r - 2.0 && dx > 0.0 {
                        Side::Right
                    } else {
                        return None;
                    };
                    Some((side, ((at.y - t) / h).clamp(0.0, 1.0) as f32))
                })
                .flatten();
            Some(Got::Move { dx, dy, out })
        }
        LEFT_DOWN => button(MouseButton::Left, true),
        LEFT_UP => button(MouseButton::Left, false),
        RIGHT_DOWN => button(MouseButton::Right, true),
        RIGHT_UP => button(MouseButton::Right, false),
        OTHER_DOWN => button(MouseButton::Middle, true),
        OTHER_UP => button(MouseButton::Middle, false),
        WHEEL => Some(Got::Wheel {
            dx: n(FIELD_WHEEL_X) as f32,
            dy: n(FIELD_WHEEL_Y) as f32,
        }),
        FLAGS => {
            let key = n(FIELD_KEY) as u16;
            // SAFETY: as above.
            let down = is_down(key, unsafe { CGEventGetFlags(e) });
            code(key).zip(down).map(|(code, down)| Got::Key {
                code,
                down,
                text: None,
            })
        }
        KEY_DOWN | KEY_UP => code(n(FIELD_KEY) as u16).map(|code| {
            let mut s = [0u16; 8];
            let mut len = 0;
            // SAFETY: the list has room for the 8 letters asked for.
            unsafe { CGEventKeyboardGetUnicodeString(e, s.len(), &mut len, s.as_mut_ptr()) };
            let text = String::from_utf16(&s[..len.min(s.len())])
                .ok()
                .filter(|s| kind == KEY_DOWN && !s.is_empty())
                // Arrows and the like are written with letters that belong to Apple.
                .filter(|s| {
                    !s.chars()
                        .any(|c| c.is_control() || ('\u{F700}'..='\u{F8FF}').contains(&c))
                });
            Got::Key {
                code,
                down: kind == KEY_DOWN,
                text,
            }
        }),
        _ => None,
    };
    if let Some(g) = got {
        let _ = ear.got.send(g);
    }
    if grabbed {
        std::ptr::null_mut()
    } else {
        e
    }
}

struct Loop(*mut c_void);
// SAFETY: a run loop may be stopped from any thread.
unsafe impl Send for Loop {}

pub struct Tap {
    ear: Arc<Ear>,
    at: Arc<Mutex<Option<Loop>>>,
}

impl Tap {
    /// None without the yes of the person.
    pub fn new(got: Sender<Got>) -> Option<Self> {
        let ear = Arc::new(Ear {
            got,
            grabbed: AtomicBool::new(false),
            tap: AtomicPtr::new(std::ptr::null_mut()),
            me: i64::from(std::process::id()),
        });
        let at = Arc::new(Mutex::new(None));
        let (ready, works) = std::sync::mpsc::channel();
        let (ear2, at2) = (Arc::clone(&ear), Arc::clone(&at));
        std::thread::spawn(move || {
            let mask = [
                LEFT_DOWN, LEFT_UP, RIGHT_DOWN, RIGHT_UP, MOVED, LEFT_DRAG, RIGHT_DRAG, KEY_DOWN,
                KEY_UP, FLAGS, WHEEL, OTHER_DOWN, OTHER_UP, OTHER_DRAG,
            ]
            .iter()
            .fold(0u64, |m, k| m | 1 << k);
            // SAFETY: the tap, its source and the ear live until the loop has ended, on this
            // thread. Everything made here is released here.
            unsafe {
                let user = Arc::as_ptr(&ear2).cast_mut().cast();
                let tap = CGEventTapCreate(0, 0, 0, mask, heard, user);
                if tap.is_null() {
                    let _ = ready.send(false);
                    return;
                }
                ear2.tap.store(tap, Ordering::Relaxed);
                let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
                let run = CFRunLoopGetCurrent();
                CFRunLoopAddSource(run, source, kCFRunLoopCommonModes);
                CGEventTapEnable(tap, true);
                *at2.lock().unwrap_or_else(|e| e.into_inner()) = Some(Loop(run));
                let _ = ready.send(true);
                CFRunLoopRun();
                at2.lock().unwrap_or_else(|e| e.into_inner()).take();
                CFMachPortInvalidate(tap);
                CFRelease(source);
                CFRelease(tap);
            }
        });
        works.recv().ok().filter(|w| *w)?;
        Some(Self { ear, at })
    }
}

impl Capture for Tap {
    fn grab(&mut self, on: bool) {
        self.ear.grabbed.store(on, Ordering::Relaxed);
        // The pointer stands still while the mouse leads another device.
        // SAFETY: takes only a flag.
        unsafe { CGAssociateMouseAndMouseCursorPosition(i32::from(!on)) };
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.grab(false);
        if let Some(l) = &*self.at.lock().unwrap_or_else(|e| e.into_inner()) {
            // SAFETY: the loop takes itself out of here before it ends.
            unsafe { CFRunLoopStop(l.0) };
        }
    }
}

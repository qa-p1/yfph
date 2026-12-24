//! A clear panel above all others, also above slides in the whole screen, that clicks go through.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSScreen, NSWindow,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo,
};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSRunLoop, NSSize};

use super::paint::Paint;
use super::{follow_all, Spot};

/// Above the menu bar, the dock and slides, like a screen saver.
const LEVEL: isize = 1_001;

pub fn run(at: Spot, mut paint: Paint, lines: &Receiver<String>) -> Result<(), String> {
    let main = MainThreadMarker::new().ok_or("not on the first thread")?;
    let app = NSApplication::sharedApplication(main);
    // No picture in the dock, and no menu.
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();

    // Windows count from the bottom of the first screen, everything else from its top.
    let top = NSScreen::screens(main)
        .firstObject()
        .map_or(f64::from(at.h), |s| s.frame().size.height);
    let rect = NSRect::new(
        NSPoint::new(f64::from(at.x), top - f64::from(at.y) - f64::from(at.h)),
        NSSize::new(f64::from(at.w), f64::from(at.h)),
    );
    // SAFETY: a plain window with good values; it is not released when closed, because we hold it.
    let win = unsafe {
        let w = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main),
            rect,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        );
        w.setReleasedWhenClosed(false);
        w
    };
    win.setOpaque(false);
    win.setHasShadow(false);
    win.setBackgroundColor(Some(&NSColor::clearColor()));
    win.setIgnoresMouseEvents(true);
    win.setLevel(LEVEL);
    win.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    let view = win.contentView().ok_or("a window without inside")?;
    view.setWantsLayer(true);
    let layer = view.layer().ok_or("a window without a layer")?;

    let (w, h) = paint.size();
    let (w, h) = (w as usize, h as usize);
    let space = CGColorSpace::new_device_rgb().ok_or("no colours")?;
    let kind = CGBitmapInfo(
        CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0,
    );
    let mut shown = false;
    let mut raised = Instant::now();
    loop {
        // The system has its turn: it draws, and moves windows when spaces change.
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.004);
        // SAFETY: the mode is a constant of the system.
        unsafe { NSRunLoop::currentRunLoop().runMode_beforeDate(NSDefaultRunLoopMode, &soon) };
        if !follow_all(&mut paint, lines, Duration::from_millis(12)) {
            return Ok(());
        }
        if paint.is_blank() {
            paint.render();
            if shown {
                win.orderOut(None);
                shown = false;
            }
            continue;
        }
        if paint.render().is_some() || !shown {
            let data = CFData::from_bytes(&paint.px);
            let from = CGDataProvider::with_cf_data(Some(&data)).ok_or("no picture")?;
            // SAFETY: the data holds `h` rows of `w` points with 4 bytes each.
            let img = unsafe {
                CGImage::new(
                    w,
                    h,
                    8,
                    32,
                    w * 4,
                    Some(&space),
                    kind,
                    Some(&from),
                    std::ptr::null(),
                    false,
                    CGColorRenderingIntent::RenderingIntentDefault,
                )
            };
            // SAFETY: a layer takes a picture as what it holds.
            unsafe { layer.setContents(img.as_deref().map(|i| i.as_ref())) };
        }
        if !shown || raised.elapsed() > Duration::from_secs(1) {
            win.orderFrontRegardless();
            raised = Instant::now();
        }
        shown = true;
    }
}

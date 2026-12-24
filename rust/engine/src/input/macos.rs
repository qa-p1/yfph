//! macOS CoreGraphics (`CGEvent`) pointer, drag, multi-click, pixel scroll, keyboard,
//! and `CGEventKeyboardSetUnicodeString` text injection backend (C1/C2).

#[cfg(target_os = "macos")]
use std::collections::BTreeSet;
#[cfg(target_os = "macos")]
use std::time::Instant;
use yfph_core::error::CoreError;
#[cfg(target_os = "macos")]
use yfph_core::model::{MediaKey, MouseButton};

#[cfg(target_os = "macos")]
use super::{keymap, InputSink, Pen, PixelCarry};

#[cfg(target_os = "macos")]
mod cg {
    use std::ffi::c_void;

    pub type CGEventRef = *mut c_void;
    pub type CGEventSourceRef = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGPoint {
        pub x: f64,
        pub y: f64,
    }

    pub const CG_HID_EVENT_TAP: u32 = 0;
    pub const CG_SCROLL_UNIT_PIXEL: u32 = 0;
    pub const CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
    pub const CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
    pub const CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
    pub const CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
    pub const CG_EVENT_MOUSE_MOVED: u32 = 5;
    pub const CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
    pub const CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7;
    pub const CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
    pub const CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
    pub const CG_EVENT_OTHER_MOUSE_DRAGGED: u32 = 27;
    pub const CG_MOUSE_EVENT_CLICK_STATE: u32 = 1;
    pub const CG_EVENT_TABLET_PROXIMITY: u32 = 24;
    pub const CG_MOUSE_EVENT_PRESSURE: u32 = 2;
    pub const CG_MOUSE_EVENT_SUBTYPE: u32 = 7;
    pub const CG_TABLET_POINT_PRESSURE: u32 = 19;
    pub const CG_TABLET_TILT_X: u32 = 20;
    pub const CG_TABLET_TILT_Y: u32 = 21;
    pub const CG_TABLET_DEVICE: u32 = 24;
    pub const CG_PROXIMITY_DEVICE: u32 = 31;
    pub const CG_PROXIMITY_CAN: u32 = 36;
    pub const CG_PROXIMITY_TOOL: u32 = 37;
    pub const CG_PROXIMITY_ENTER: u32 = 38;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGRect {
        pub origin: CGPoint,
        pub size: CGPoint,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        pub fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
        pub fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
        pub fn CGEventCreateMouseEvent(
            source: CGEventSourceRef,
            mouse_type: u32,
            mouse_cursor_position: CGPoint,
            mouse_button: u32,
        ) -> CGEventRef;
        pub fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
        pub fn CGEventCreateScrollWheelEvent(
            source: CGEventSourceRef,
            units: u32,
            wheel_count: u32,
            wheel1: i32,
            wheel2: i32,
        ) -> CGEventRef;
        pub fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        pub fn CGEventKeyboardSetUnicodeString(
            event: CGEventRef,
            string_length: usize,
            unicode_string: *const u16,
        );
        pub fn CGEventSetDoubleValueField(event: CGEventRef, field: u32, value: f64);
        pub fn CGEventSetType(event: CGEventRef, kind: u32);
        pub fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
        pub fn CGDisplayBounds(id: u32) -> CGRect;
        pub fn CGEventPost(tap: u32, event: CGEventRef);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        pub fn CFRelease(cf: *const c_void);
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        pub fn AXIsProcessTrusted() -> bool;
        pub fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    }
}

/// Checks macOS Accessibility permission without prompting.
pub fn is_accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: `AXIsProcessTrusted` takes no arguments and returns a boolean trust status.
        unsafe { cg::AXIsProcessTrusted() }
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Lets the Mac ask the person for it, which also puts yfph into the list in its settings.
#[cfg(target_os = "macos")]
pub fn ask_accessibility() {
    use objc2_foundation::{NSDictionary, NSNumber, NSString};
    let key = NSString::from_str("AXTrustedCheckOptionPrompt");
    let ask = NSDictionary::from_slices(&[&*key], &[&*NSNumber::new_bool(true)]);
    // SAFETY: a dictionary of Foundation is one of CoreFoundation too, and lives through the call.
    unsafe { cg::AXIsProcessTrustedWithOptions(objc2::rc::Retained::as_ptr(&ask).cast()) };
}

#[cfg(target_os = "macos")]
pub struct MacOsInput {
    carry: PixelCarry,
    held_keys: BTreeSet<u16>,
    held_buttons: BTreeSet<u8>,
    last_click_time: Option<Instant>,
    last_click_pos: cg::CGPoint,
    click_count: i64,
    pen: Pen,
}

#[cfg(target_os = "macos")]
impl MacOsInput {
    pub fn new() -> Result<Self, CoreError> {
        if !is_accessibility_trusted() {
            return Err(CoreError::NeedsSetup);
        }
        Ok(Self {
            carry: PixelCarry::default(),
            held_keys: BTreeSet::new(),
            held_buttons: BTreeSet::new(),
            last_click_time: None,
            last_click_pos: cg::CGPoint::default(),
            click_count: 1,
            pen: Pen::default(),
        })
    }

    fn current_cursor() -> cg::CGPoint {
        // SAFETY: `CGEventCreate(null)` creates an event capturing the current cursor position; we release it immediately.
        unsafe {
            let ev = cg::CGEventCreate(std::ptr::null_mut());
            if ev.is_null() {
                return cg::CGPoint::default();
            }
            let pt = cg::CGEventGetLocation(ev);
            cg::CFRelease(ev);
            pt
        }
    }

    /// A place of the whole desktop, from 0 to 1, in points.
    fn on_desktop(x: f64, y: f64) -> cg::CGPoint {
        let mut ids = [0u32; 16];
        let mut n = 0;
        // SAFETY: the list has room for the 16 screens asked for.
        unsafe { cg::CGGetActiveDisplayList(16, ids.as_mut_ptr(), &mut n) };
        let (mut a, mut b) = (
            cg::CGPoint {
                x: f64::MAX,
                y: f64::MAX,
            },
            cg::CGPoint {
                x: f64::MIN,
                y: f64::MIN,
            },
        );
        for id in &ids[..(n as usize).min(16)] {
            // SAFETY: `id` is from the list above.
            let r = unsafe { cg::CGDisplayBounds(*id) };
            a.x = a.x.min(r.origin.x);
            a.y = a.y.min(r.origin.y);
            b.x = b.x.max(r.origin.x + r.size.x);
            b.y = b.y.max(r.origin.y + r.size.y);
        }
        if n == 0 {
            return Self::current_cursor();
        }
        cg::CGPoint {
            x: a.x + x.clamp(0.0, 1.0) * (b.x - a.x - 1.0),
            y: a.y + y.clamp(0.0, 1.0) * (b.y - a.y - 1.0),
        }
    }

    /// Moves, or drags while a button is held, as macOS tells the two apart.
    fn go(&mut self, pt: cg::CGPoint) {
        let (ev_type, btn) = if self.held_buttons.contains(&0) {
            (cg::CG_EVENT_LEFT_MOUSE_DRAGGED, 0)
        } else if self.held_buttons.contains(&1) {
            (cg::CG_EVENT_RIGHT_MOUSE_DRAGGED, 1)
        } else if self.held_buttons.contains(&2) {
            (cg::CG_EVENT_OTHER_MOUSE_DRAGGED, 2)
        } else {
            (cg::CG_EVENT_MOUSE_MOVED, 0)
        };
        // SAFETY: Passing valid cursor point and event type to `CGEventCreateMouseEvent`.
        let ev = unsafe { cg::CGEventCreateMouseEvent(std::ptr::null_mut(), ev_type, pt, btn) };
        Self::post_and_release(ev);
    }

    fn post_and_release(ev: cg::CGEventRef) {
        if ev.is_null() {
            return;
        }
        // SAFETY: `ev` is a non-null CoreGraphics event owned by this function and released immediately after posting.
        unsafe {
            cg::CGEventPost(cg::CG_HID_EVENT_TAP, ev);
            cg::CFRelease(ev);
        }
    }
}

#[cfg(target_os = "macos")]
impl InputSink for MacOsInput {
    fn move_by(&mut self, dx: f32, dy: f32) {
        let (ix, iy) = self.carry.push(dx, dy);
        if ix == 0 && iy == 0 {
            return;
        }
        let mut pt = Self::current_cursor();
        pt.x += f64::from(ix);
        pt.y += f64::from(iy);
        self.go(pt);
    }

    fn move_to(&mut self, x: f64, y: f64) {
        self.go(Self::on_desktop(x, y));
    }

    fn pen(&mut self, p: Pen) {
        const DEVICE: i64 = 0x7966;
        let was = self.pen;
        let near = p.near || p.down;
        let was_near = was.near || was.down;
        if !near && !was_near {
            return;
        }
        let at = if near { p } else { was };
        let pt = Self::on_desktop(at.x, at.y);
        let proximity = |enter: bool, eraser: bool| {
            // SAFETY: a new event whose fields are set before it is posted; null is checked.
            unsafe {
                let ev = cg::CGEventCreate(std::ptr::null_mut());
                if ev.is_null() {
                    return;
                }
                cg::CGEventSetType(ev, cg::CG_EVENT_TABLET_PROXIMITY);
                cg::CGEventSetIntegerValueField(ev, cg::CG_PROXIMITY_DEVICE, DEVICE);
                // Device, position, pressure and tilt.
                cg::CGEventSetIntegerValueField(ev, cg::CG_PROXIMITY_CAN, 0x05C7);
                cg::CGEventSetIntegerValueField(
                    ev,
                    cg::CG_PROXIMITY_TOOL,
                    if eraser { 3 } else { 1 },
                );
                cg::CGEventSetIntegerValueField(ev, cg::CG_PROXIMITY_ENTER, enter.into());
                Self::post_and_release(ev);
            }
        };
        if near && (!was_near || was.eraser != p.eraser) {
            proximity(true, p.eraser);
        }
        let kind = match (was.down, p.down) {
            (false, true) => cg::CG_EVENT_LEFT_MOUSE_DOWN,
            (true, true) => cg::CG_EVENT_LEFT_MOUSE_DRAGGED,
            (true, false) => cg::CG_EVENT_LEFT_MOUSE_UP,
            (false, false) => cg::CG_EVENT_MOUSE_MOVED,
        };
        let press = if p.down {
            f64::from(p.pressure.clamp(0.0, 1.0))
        } else {
            0.0
        };
        // SAFETY: a new event whose fields are set before it is posted; null is checked.
        unsafe {
            let ev = cg::CGEventCreateMouseEvent(std::ptr::null_mut(), kind, pt, 0);
            if !ev.is_null() {
                cg::CGEventSetIntegerValueField(ev, cg::CG_MOUSE_EVENT_CLICK_STATE, 1);
                cg::CGEventSetIntegerValueField(ev, cg::CG_MOUSE_EVENT_SUBTYPE, 1);
                cg::CGEventSetIntegerValueField(ev, cg::CG_TABLET_DEVICE, DEVICE);
                cg::CGEventSetDoubleValueField(ev, cg::CG_MOUSE_EVENT_PRESSURE, press);
                cg::CGEventSetDoubleValueField(ev, cg::CG_TABLET_POINT_PRESSURE, press);
                cg::CGEventSetDoubleValueField(
                    ev,
                    cg::CG_TABLET_TILT_X,
                    f64::from(at.tilt_x) / 90.0,
                );
                cg::CGEventSetDoubleValueField(
                    ev,
                    cg::CG_TABLET_TILT_Y,
                    f64::from(at.tilt_y) / 90.0,
                );
                Self::post_and_release(ev);
            }
        }
        if !near {
            proximity(false, was.eraser);
        }
        self.pen = p;
    }

    fn scroll(&mut self, dx: f32, dy: f32) {
        // macOS smooth scroll in pixels (`kCGScrollEventUnitPixel`).
        let ev = unsafe {
            // SAFETY: Valid pixel scroll event parameters passed to `CGEventCreateScrollWheelEvent`.
            cg::CGEventCreateScrollWheelEvent(
                std::ptr::null_mut(),
                cg::CG_SCROLL_UNIT_PIXEL,
                2,
                dy.round() as i32,
                dx.round() as i32,
            )
        };
        Self::post_and_release(ev);
    }

    fn button(&mut self, b: MouseButton, down: bool) {
        let pt = Self::current_cursor();
        let (id, ev_type, btn_num) = match (b, down) {
            (MouseButton::Left, true) => (0, cg::CG_EVENT_LEFT_MOUSE_DOWN, 0),
            (MouseButton::Left, false) => (0, cg::CG_EVENT_LEFT_MOUSE_UP, 0),
            (MouseButton::Right, true) => (1, cg::CG_EVENT_RIGHT_MOUSE_DOWN, 1),
            (MouseButton::Right, false) => (1, cg::CG_EVENT_RIGHT_MOUSE_UP, 1),
            (MouseButton::Middle, true) => (2, cg::CG_EVENT_OTHER_MOUSE_DOWN, 2),
            (MouseButton::Middle, false) => (2, cg::CG_EVENT_OTHER_MOUSE_UP, 2),
        };
        if down {
            self.held_buttons.insert(id);
            // Count double and triple clicks within 400 ms and 6 px radius (C1).
            let now = Instant::now();
            let close = (pt.x - self.last_click_pos.x).hypot(pt.y - self.last_click_pos.y) <= 6.0;
            let fast = self
                .last_click_time
                .is_some_and(|t| now.duration_since(t).as_millis() <= 400);
            self.click_count = if close && fast {
                (self.click_count + 1).min(3)
            } else {
                1
            };
            self.last_click_time = Some(now);
            self.last_click_pos = pt;
        } else {
            self.held_buttons.remove(&id);
        }
        // SAFETY: Valid CoreGraphics mouse event creation and click-state field update.
        unsafe {
            let ev = cg::CGEventCreateMouseEvent(std::ptr::null_mut(), ev_type, pt, btn_num);
            if !ev.is_null() {
                cg::CGEventSetIntegerValueField(
                    ev,
                    cg::CG_MOUSE_EVENT_CLICK_STATE,
                    self.click_count,
                );
                Self::post_and_release(ev);
            }
        }
    }

    fn key(&mut self, hid: u16, down: bool) {
        if let Some(m) = keymap::lookup_hid(hid) {
            if down {
                self.held_keys.insert(hid);
            } else {
                self.held_keys.remove(&hid);
            }
            // SAFETY: Valid virtual keycode and boolean down flag passed to `CGEventCreateKeyboardEvent`.
            let ev =
                unsafe { cg::CGEventCreateKeyboardEvent(std::ptr::null_mut(), m.mac_code, down) };
            Self::post_and_release(ev);
        }
    }

    fn text(&mut self, s: &str, back: u32) {
        for _ in 0..back {
            self.key(0x2A, true);
            self.key(0x2A, false);
        }
        let utf16: Vec<u16> = s.encode_utf16().collect();
        for chunk in utf16.chunks(20) {
            // SAFETY: `chunk` is a valid UTF-16 slice passed to `CGEventKeyboardSetUnicodeString`.
            unsafe {
                let down = cg::CGEventCreateKeyboardEvent(std::ptr::null_mut(), 0, true);
                if !down.is_null() {
                    cg::CGEventKeyboardSetUnicodeString(down, chunk.len(), chunk.as_ptr());
                    Self::post_and_release(down);
                }
                let up = cg::CGEventCreateKeyboardEvent(std::ptr::null_mut(), 0, false);
                if !up.is_null() {
                    cg::CGEventKeyboardSetUnicodeString(up, chunk.len(), chunk.as_ptr());
                    Self::post_and_release(up);
                }
            }
        }
    }

    fn media(&mut self, k: MediaKey) {
        let hid = match k {
            MediaKey::Mute => 0x43,
            MediaKey::Down => 0x44,
            MediaKey::Up => 0x45,
            _ => 0x2C,
        };
        self.key(hid, true);
        self.key(hid, false);
    }

    fn zoom(&mut self, d: f32) {
        self.key(0xE3, true); // Cmd
        self.scroll(0.0, d * 15.0);
        self.key(0xE3, false);
    }

    fn release_all(&mut self) {
        let keys: Vec<u16> = self.held_keys.iter().copied().collect();
        for hid in keys {
            self.key(hid, false);
        }
        let btns: Vec<u8> = self.held_buttons.iter().copied().collect();
        for id in btns {
            let b = match id {
                0 => MouseButton::Left,
                1 => MouseButton::Right,
                _ => MouseButton::Middle,
            };
            self.button(b, false);
        }
        self.pen(Pen::default());
        self.carry.reset();
    }
}

#[cfg(not(target_os = "macos"))]
pub struct MacOsInput;

#[cfg(not(target_os = "macos"))]
impl MacOsInput {
    pub fn new() -> Result<Self, CoreError> {
        Err(CoreError::NotSupported)
    }
}

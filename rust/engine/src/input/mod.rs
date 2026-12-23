//! Cross-platform mouse, keyboard, and text injection (C1 & C2).

pub mod keymap;
pub mod linux;
pub mod macos;
#[cfg(target_os = "linux")]
pub mod paste;
pub mod pen;
pub mod text;
pub mod windows;

use std::collections::BTreeSet;

pub use pen::Pen;
use yfph_core::error::CoreError;
use yfph_core::model::{MediaKey, MouseButton, RoleId};

/// Accumulates fractional logical pixels so slow sub-pixel moves never get lost (C1).
#[derive(Debug, Default, Clone, Copy)]
pub struct PixelCarry {
    rem_x: f32,
    rem_y: f32,
}

impl PixelCarry {
    pub fn push(&mut self, dx: f32, dy: f32) -> (i32, i32) {
        self.rem_x += dx;
        self.rem_y += dy;
        let ix = self.rem_x.trunc() as i32;
        let iy = self.rem_y.trunc() as i32;
        self.rem_x -= ix as f32;
        self.rem_y -= iy as f32;
        (ix, iy)
    }

    pub fn reset(&mut self) {
        self.rem_x = 0.0;
        self.rem_y = 0.0;
    }
}

/// System input sink interface (`docs/architecture.md`).
pub trait InputSink: Send {
    fn move_by(&mut self, dx: f32, dy: f32);
    /// Puts the pointer at a place of the whole desktop, from 0 to 1.
    fn move_to(&mut self, x: f64, y: f64);
    fn pen(&mut self, p: Pen);
    fn scroll(&mut self, dx: f32, dy: f32);
    fn button(&mut self, b: MouseButton, down: bool);
    fn key(&mut self, hid: u16, down: bool);
    fn text(&mut self, s: &str, back: u32);
    fn media(&mut self, k: MediaKey);
    fn zoom(&mut self, d: f32);
    fn release_all(&mut self);
}

impl InputSink for Box<dyn InputSink> {
    fn move_by(&mut self, dx: f32, dy: f32) {
        (**self).move_by(dx, dy)
    }
    fn move_to(&mut self, x: f64, y: f64) {
        (**self).move_to(x, y)
    }
    fn pen(&mut self, p: Pen) {
        (**self).pen(p)
    }
    fn scroll(&mut self, dx: f32, dy: f32) {
        (**self).scroll(dx, dy)
    }
    fn button(&mut self, b: MouseButton, down: bool) {
        (**self).button(b, down)
    }
    fn key(&mut self, hid: u16, down: bool) {
        (**self).key(hid, down)
    }
    fn text(&mut self, s: &str, back: u32) {
        (**self).text(s, back)
    }
    fn media(&mut self, k: MediaKey) {
        (**self).media(k)
    }
    fn zoom(&mut self, d: f32) {
        (**self).zoom(d)
    }
    fn release_all(&mut self) {
        (**self).release_all()
    }
}

/// Returns true if a role authorizes injecting `in.*` events.
pub fn is_input_role(role: RoleId) -> bool {
    matches!(
        role,
        RoleId::Touchpad
            | RoleId::Keyboard
            | RoleId::Slides
            | RoleId::Media
            | RoleId::Draw
            | RoleId::Remote
            | RoleId::Screen
            | RoleId::Stream
            | RoleId::Access
    )
}

/// Opens the current operating system's native input injection backend.
pub fn system_input() -> Result<Box<dyn InputSink>, CoreError> {
    #[cfg(target_os = "windows")]
    {
        windows::WindowsInput::new().map(|v| Box::new(v) as Box<dyn InputSink>)
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacOsInput::new().map(|v| Box::new(v) as Box<dyn InputSink>)
    }
    #[cfg(target_os = "linux")]
    {
        linux::LinuxInput::new().map(|v| Box::new(v) as Box<dyn InputSink>)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err(CoreError::NotSupported)
    }
}

/// Recorded input action for engine tests without needing real OS hardware.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordedInputEvent {
    Move(i32, i32),
    MoveTo(f64, f64),
    Pen(Pen),
    Scroll(f32, f32),
    Button(MouseButton, bool),
    Key(u16, bool),
    Text { s: String, back: u32 },
    Media(MediaKey),
    Zoom(f32),
}

/// Deterministic in-memory [InputSink] tracking integer carried deltas and held keys/buttons.
#[derive(Debug, Default)]
pub struct RecordingInput {
    pub events: Vec<RecordedInputEvent>,
    pub held_keys: BTreeSet<u16>,
    pub held_buttons: BTreeSet<u8>,
    pen_near: bool,
    carry: PixelCarry,
}

impl RecordingInput {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn total_move(&self) -> (i32, i32) {
        self.events.iter().fold((0, 0), |(ax, ay), ev| match ev {
            RecordedInputEvent::Move(dx, dy) => (ax + dx, ay + dy),
            _ => (ax, ay),
        })
    }

    fn btn_id(b: MouseButton) -> u8 {
        match b {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
        }
    }

    fn btn_from_id(id: u8) -> MouseButton {
        match id {
            0 => MouseButton::Left,
            1 => MouseButton::Right,
            _ => MouseButton::Middle,
        }
    }
}

impl InputSink for RecordingInput {
    fn move_by(&mut self, dx: f32, dy: f32) {
        let (ix, iy) = self.carry.push(dx, dy);
        if ix != 0 || iy != 0 {
            self.events.push(RecordedInputEvent::Move(ix, iy));
        }
    }

    fn move_to(&mut self, x: f64, y: f64) {
        self.events.push(RecordedInputEvent::MoveTo(x, y));
    }

    fn pen(&mut self, p: Pen) {
        self.pen_near = p.near || p.down;
        self.events.push(RecordedInputEvent::Pen(p));
    }

    fn scroll(&mut self, dx: f32, dy: f32) {
        self.events.push(RecordedInputEvent::Scroll(dx, dy));
    }

    fn button(&mut self, b: MouseButton, down: bool) {
        let id = Self::btn_id(b);
        if down {
            self.held_buttons.insert(id);
        } else {
            self.held_buttons.remove(&id);
        }
        self.events.push(RecordedInputEvent::Button(b, down));
    }

    fn key(&mut self, hid: u16, down: bool) {
        if down {
            self.held_keys.insert(hid);
        } else {
            self.held_keys.remove(&hid);
        }
        self.events.push(RecordedInputEvent::Key(hid, down));
    }

    fn text(&mut self, s: &str, back: u32) {
        self.events.push(RecordedInputEvent::Text {
            s: s.to_owned(),
            back,
        });
    }

    fn media(&mut self, k: MediaKey) {
        self.events.push(RecordedInputEvent::Media(k));
    }

    fn zoom(&mut self, d: f32) {
        self.events.push(RecordedInputEvent::Zoom(d));
    }

    fn release_all(&mut self) {
        let keys: Vec<u16> = self.held_keys.iter().copied().collect();
        for hid in keys {
            self.key(hid, false);
        }
        let buttons: Vec<u8> = self.held_buttons.iter().copied().collect();
        for id in buttons {
            self.button(Self::btn_from_id(id), false);
        }
        if self.pen_near {
            self.pen(Pen::default());
        }
        self.carry.reset();
    }
}

/// Thread-safe shared wrapper allowing tests and multiple engine components to share an [`InputSink`].
pub struct SharedInput<T: InputSink>(pub std::sync::Arc<std::sync::Mutex<T>>);

impl<T: InputSink> InputSink for SharedInput<T> {
    fn move_by(&mut self, dx: f32, dy: f32) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .move_by(dx, dy);
    }

    fn move_to(&mut self, x: f64, y: f64) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .move_to(x, y);
    }

    fn pen(&mut self, p: Pen) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).pen(p);
    }

    fn scroll(&mut self, dx: f32, dy: f32) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .scroll(dx, dy);
    }

    fn button(&mut self, b: MouseButton, down: bool) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .button(b, down);
    }

    fn key(&mut self, hid: u16, down: bool) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .key(hid, down);
    }

    fn text(&mut self, s: &str, back: u32) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .text(s, back);
    }

    fn media(&mut self, k: MediaKey) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).media(k);
    }

    fn zoom(&mut self, d: f32) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).zoom(d);
    }

    fn release_all(&mut self) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .release_all();
    }
}

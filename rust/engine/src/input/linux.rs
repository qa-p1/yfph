//! Linux `/dev/uinput` pointer, hi-res scroll, keyboard, and clipboard-fallback Unicode text input (C1/C2).

#[cfg(target_os = "linux")]
use std::collections::BTreeSet;
#[cfg(target_os = "linux")]
use std::io::Write;
#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

#[cfg(target_os = "linux")]
use evdev::{
    uinput::VirtualDevice, AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode,
};
use yfph_core::error::CoreError;
#[cfg(target_os = "linux")]
use yfph_core::model::{MediaKey, MouseButton};

#[cfg(target_os = "linux")]
use super::{keymap, text, InputSink, PixelCarry};

#[cfg(target_os = "linux")]
pub struct LinuxInput {
    dev: VirtualDevice,
    carry: PixelCarry,
    scroll_carry: PixelCarry,
    held_keys: BTreeSet<u16>,
    held_buttons: BTreeSet<u16>,
}

#[cfg(target_os = "linux")]
impl LinuxInput {
    pub fn new() -> Result<Self, CoreError> {
        let mut keys = AttributeSet::<KeyCode>::new();
        for m in keymap::HID_KEYMAP {
            keys.insert(KeyCode::new(m.linux_evdev));
        }
        for k in [
            KeyCode::BTN_LEFT,
            KeyCode::BTN_RIGHT,
            KeyCode::BTN_MIDDLE,
            KeyCode::KEY_PLAYPAUSE,
            KeyCode::KEY_NEXTSONG,
            KeyCode::KEY_PREVIOUSSONG,
            KeyCode::KEY_MUTE,
            KeyCode::KEY_VOLUMEUP,
            KeyCode::KEY_VOLUMEDOWN,
        ] {
            keys.insert(k);
        }

        let mut rels = AttributeSet::<RelativeAxisCode>::new();
        rels.insert(RelativeAxisCode::REL_X);
        rels.insert(RelativeAxisCode::REL_Y);
        rels.insert(RelativeAxisCode::REL_WHEEL);
        rels.insert(RelativeAxisCode::REL_HWHEEL);
        rels.insert(RelativeAxisCode::REL_WHEEL_HI_RES);
        rels.insert(RelativeAxisCode::REL_HWHEEL_HI_RES);

        let dev = VirtualDevice::builder()
            .map_err(|_| CoreError::NeedsSetup)?
            .name("yfph virtual input")
            .with_keys(&keys)
            .map_err(|_| CoreError::NeedsSetup)?
            .with_relative_axes(&rels)
            .map_err(|_| CoreError::NeedsSetup)?
            .build()
            .map_err(|_| CoreError::NeedsSetup)?;

        Ok(Self {
            dev,
            carry: PixelCarry::default(),
            scroll_carry: PixelCarry::default(),
            held_keys: BTreeSet::new(),
            held_buttons: BTreeSet::new(),
        })
    }

    fn emit(&mut self, events: &[InputEvent]) {
        let _ = self.dev.emit(events);
    }

    fn paste_unicode(&mut self, s: &str) {
        // Save current clipboard, paste via Ctrl+V, then restore previous clipboard content.
        let use_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let prev = if use_wayland {
            Command::new("wl-paste")
                .arg("--no-newline")
                .output()
                .ok()
                .map(|o| o.stdout)
        } else {
            Command::new("xclip")
                .args(["-o", "-selection", "clipboard"])
                .output()
                .ok()
                .map(|o| o.stdout)
        };

        let copied = if use_wayland {
            Command::new("wl-copy")
                .stdin(Stdio::piped())
                .spawn()
                .ok()
                .and_then(|mut c| {
                    c.stdin.take()?.write_all(s.as_bytes()).ok()?;
                    c.wait().ok()
                })
                .is_some()
        } else {
            Command::new("xclip")
                .args(["-i", "-selection", "clipboard"])
                .stdin(Stdio::piped())
                .spawn()
                .ok()
                .and_then(|mut c| {
                    c.stdin.take()?.write_all(s.as_bytes()).ok()?;
                    c.wait().ok()
                })
                .is_some()
        };

        if copied {
            self.key(0xE0, true); // LCtrl
            self.key(0x19, true); // V
            self.key(0x19, false);
            self.key(0xE0, false);
            std::thread::sleep(std::time::Duration::from_millis(25));
            if let Some(old) = prev {
                if use_wayland {
                    if let Ok(mut c) = Command::new("wl-copy").stdin(Stdio::piped()).spawn() {
                        if let Some(mut stdin) = c.stdin.take() {
                            let _ = stdin.write_all(&old);
                        }
                        let _ = c.wait();
                    }
                } else if let Ok(mut c) = Command::new("xclip")
                    .args(["-i", "-selection", "clipboard"])
                    .stdin(Stdio::piped())
                    .spawn()
                {
                    if let Some(mut stdin) = c.stdin.take() {
                        let _ = stdin.write_all(&old);
                    }
                    let _ = c.wait();
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl InputSink for LinuxInput {
    fn move_by(&mut self, dx: f32, dy: f32) {
        let (ix, iy) = self.carry.push(dx, dy);
        let mut evs = Vec::with_capacity(2);
        if ix != 0 {
            evs.push(InputEvent::new(
                EventType::RELATIVE.0,
                RelativeAxisCode::REL_X.0,
                ix,
            ));
        }
        if iy != 0 {
            evs.push(InputEvent::new(
                EventType::RELATIVE.0,
                RelativeAxisCode::REL_Y.0,
                iy,
            ));
        }
        if !evs.is_empty() {
            self.emit(&evs);
        }
    }

    fn scroll(&mut self, dx: f32, dy: f32) {
        // High-resolution wheel uses 120 units per detent (REL_WHEEL_HI_RES / REL_HWHEEL_HI_RES).
        let (hx, hy) = self.scroll_carry.push(dx * 8.0, dy * 8.0);
        let mut evs = Vec::with_capacity(2);
        if hy != 0 {
            evs.push(InputEvent::new(
                EventType::RELATIVE.0,
                RelativeAxisCode::REL_WHEEL_HI_RES.0,
                hy,
            ));
        }
        if hx != 0 {
            evs.push(InputEvent::new(
                EventType::RELATIVE.0,
                RelativeAxisCode::REL_HWHEEL_HI_RES.0,
                hx,
            ));
        }
        if !evs.is_empty() {
            self.emit(&evs);
        }
    }

    fn button(&mut self, b: MouseButton, down: bool) {
        let code = match b {
            MouseButton::Left => KeyCode::BTN_LEFT.0,
            MouseButton::Right => KeyCode::BTN_RIGHT.0,
            MouseButton::Middle => KeyCode::BTN_MIDDLE.0,
        };
        if down {
            self.held_buttons.insert(code);
        } else {
            self.held_buttons.remove(&code);
        }
        self.emit(&[InputEvent::new(
            EventType::KEY.0,
            code,
            if down { 1 } else { 0 },
        )]);
    }

    fn key(&mut self, hid: u16, down: bool) {
        if let Some(m) = keymap::lookup_hid(hid) {
            if down {
                self.held_keys.insert(m.linux_evdev);
            } else {
                self.held_keys.remove(&m.linux_evdev);
            }
            self.emit(&[InputEvent::new(
                EventType::KEY.0,
                m.linux_evdev,
                if down { 1 } else { 0 },
            )]);
        }
    }

    fn text(&mut self, s: &str, back: u32) {
        for _ in 0..back {
            self.key(0x2A, true);
            self.key(0x2A, false);
        }
        for seg in text::segment_text(s) {
            match seg {
                text::TextSegment::Direct(keys) => {
                    for (hid, shift) in keys {
                        if shift {
                            self.key(0xE1, true);
                        }
                        self.key(hid, true);
                        self.key(hid, false);
                        if shift {
                            self.key(0xE1, false);
                        }
                    }
                }
                text::TextSegment::Unicode(uni) => {
                    self.paste_unicode(&uni);
                }
            }
        }
    }

    fn media(&mut self, k: MediaKey) {
        let (_, _, ev) = keymap::media_codes(k);
        self.emit(&[InputEvent::new(EventType::KEY.0, ev, 1)]);
        self.emit(&[InputEvent::new(EventType::KEY.0, ev, 0)]);
    }

    fn zoom(&mut self, d: f32) {
        self.key(0xE0, true);
        self.scroll(0.0, d * 15.0);
        self.key(0xE0, false);
    }

    fn release_all(&mut self) {
        let keys: Vec<u16> = self.held_keys.iter().copied().collect();
        for code in keys {
            self.emit(&[InputEvent::new(EventType::KEY.0, code, 0)]);
        }
        self.held_keys.clear();
        let btns: Vec<u16> = self.held_buttons.iter().copied().collect();
        for code in btns {
            self.emit(&[InputEvent::new(EventType::KEY.0, code, 0)]);
        }
        self.held_buttons.clear();
        self.carry.reset();
        self.scroll_carry.reset();
    }
}

#[cfg(not(target_os = "linux"))]
pub struct LinuxInput;

#[cfg(not(target_os = "linux"))]
impl LinuxInput {
    pub fn new() -> Result<Self, CoreError> {
        Err(CoreError::NotSupported)
    }
}

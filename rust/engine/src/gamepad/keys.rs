//! Key-and-mouse mapped gamepad fallback (G1, primary mode on macOS).

use std::collections::HashSet;

use tokio::sync::watch;

use crate::gamepad::{buttons, Pad, PadState};
use crate::input::InputSink;

/// Maps Xbox gamepad buttons and sticks onto keyboard keys and mouse deltas.
pub struct KeyMapPad<I: InputSink> {
    input: I,
    held_keys: HashSet<u16>,
    rumble_rx: watch::Receiver<(u8, u8)>,
}

/// Default Xbox-to-HID-usage mapping (WASD + Space + Shift + E + Q + Esc + Enter).
const BUTTON_MAP: &[(u32, u16)] = &[
    (buttons::A, 0x2C),          // Space (Jump)
    (buttons::B, 0xE1),          // Left Shift (Crouch / Sprint)
    (buttons::X, 0x08),          // E (Interact)
    (buttons::Y, 0x14),          // Q (Swap)
    (buttons::LB, 0x1E),         // 1
    (buttons::RB, 0x1F),         // 2
    (buttons::START, 0x29),      // Escape
    (buttons::BACK, 0x2B),       // Tab
    (buttons::DPAD_UP, 0x52),    // Up arrow
    (buttons::DPAD_DOWN, 0x51),  // Down arrow
    (buttons::DPAD_LEFT, 0x50),  // Left arrow
    (buttons::DPAD_RIGHT, 0x4F), // Right arrow
];

const KEY_W: u16 = 0x1A;
const KEY_A: u16 = 0x04;
const KEY_S: u16 = 0x16;
const KEY_D: u16 = 0x07;
const STICK_THRESHOLD: i16 = 9_800; // ~30% throw triggers digital WASD key

impl<I: InputSink> KeyMapPad<I> {
    pub fn new(input: I) -> Self {
        let (_tx, rumble_rx) = watch::channel((0, 0));
        Self {
            input,
            held_keys: HashSet::new(),
            rumble_rx,
        }
    }

    pub fn input(&self) -> &I {
        &self.input
    }

    pub fn held_keys(&self) -> &HashSet<u16> {
        &self.held_keys
    }

    fn sync_key(&mut self, hid: u16, want_down: bool) {
        let is_down = self.held_keys.contains(&hid);
        if want_down && !is_down {
            self.held_keys.insert(hid);
            self.input.key(hid, true);
        } else if !want_down && is_down {
            self.held_keys.remove(&hid);
            self.input.key(hid, false);
        }
    }
}

impl<I: InputSink> Pad for KeyMapPad<I> {
    fn set(&mut self, s: &PadState) {
        for &(mask, hid) in BUTTON_MAP {
            self.sync_key(hid, (s.buttons & mask) != 0);
        }

        // Left stick -> WASD
        self.sync_key(KEY_A, s.lx <= -STICK_THRESHOLD);
        self.sync_key(KEY_D, s.lx >= STICK_THRESHOLD);
        self.sync_key(KEY_W, s.ly >= STICK_THRESHOLD);
        self.sync_key(KEY_S, s.ly <= -STICK_THRESHOLD);

        // Right stick -> relative mouse look
        if s.rx != 0 || s.ry != 0 {
            let dx = (f32::from(s.rx) / 32767.0) * 14.0;
            let dy = -(f32::from(s.ry) / 32767.0) * 14.0;
            self.input.move_by(dx, dy);
        }
    }

    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        self.rumble_rx.clone()
    }
}

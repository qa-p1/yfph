//! Windows `SendInput` backend with 1/120 wheel steps and `KEYEVENTF_UNICODE` text injection (C1/C2).

#[cfg(target_os = "windows")]
use std::collections::BTreeSet;
use yfph_core::error::CoreError;
#[cfg(target_os = "windows")]
use yfph_core::model::{MediaKey, MouseButton};

#[cfg(target_os = "windows")]
use super::{keymap, InputSink, PixelCarry};

#[cfg(target_os = "windows")]
mod win32 {
    pub const INPUT_MOUSE: u32 = 0;
    pub const INPUT_KEYBOARD: u32 = 1;
    pub const MOUSEEVENTF_MOVE: u32 = 0x0001;
    pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
    pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
    pub const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
    pub const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
    pub const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
    pub const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
    pub const MOUSEEVENTF_WHEEL: u32 = 0x0800;
    pub const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
    pub const KEYEVENTF_KEYUP: u32 = 0x0002;
    pub const KEYEVENTF_UNICODE: u32 = 0x0004;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct MouseInput {
        pub dx: i32,
        pub dy: i32,
        pub mouse_data: u32,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct KeybdInput {
        pub w_vk: u16,
        pub w_scan: u16,
        pub dw_flags: u32,
        pub time: u32,
        pub dw_extra_info: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct HardwareInput {
        pub u_msg: u32,
        pub w_param_l: u16,
        pub w_param_h: u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union InputUnion {
        pub mi: MouseInput,
        pub ki: KeybdInput,
        pub hi: HardwareInput,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Input {
        pub r#type: u32,
        pub u: InputUnion,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn SendInput(c_inputs: u32, p_inputs: *const Input, cb_size: i32) -> u32;
    }
}

#[cfg(target_os = "windows")]
pub struct WindowsInput {
    carry: PixelCarry,
    scroll_carry: PixelCarry,
    held_keys: BTreeSet<u16>,
    held_buttons: BTreeSet<u8>,
}

#[cfg(target_os = "windows")]
impl WindowsInput {
    pub fn new() -> Result<Self, CoreError> {
        Ok(Self {
            carry: PixelCarry::default(),
            scroll_carry: PixelCarry::default(),
            held_keys: BTreeSet::new(),
            held_buttons: BTreeSet::new(),
        })
    }

    fn send(inputs: &[win32::Input]) {
        if inputs.is_empty() {
            return;
        }
        // SAFETY: `inputs` is a valid contiguous slice of `win32::Input` structs with matching `cb_size`.
        unsafe {
            win32::SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<win32::Input>() as i32,
            );
        }
    }

    fn mouse(dx: i32, dy: i32, data: u32, flags: u32) -> win32::Input {
        win32::Input {
            r#type: win32::INPUT_MOUSE,
            u: win32::InputUnion {
                mi: win32::MouseInput {
                    dx,
                    dy,
                    mouse_data: data,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }

    fn kb(vk: u16, scan: u16, flags: u32) -> win32::Input {
        win32::Input {
            r#type: win32::INPUT_KEYBOARD,
            u: win32::InputUnion {
                ki: win32::KeybdInput {
                    w_vk: vk,
                    w_scan: scan,
                    dw_flags: flags,
                    time: 0,
                    dw_extra_info: 0,
                },
            },
        }
    }
}

#[cfg(target_os = "windows")]
impl InputSink for WindowsInput {
    fn move_by(&mut self, dx: f32, dy: f32) {
        let (ix, iy) = self.carry.push(dx, dy);
        if ix != 0 || iy != 0 {
            Self::send(&[Self::mouse(ix, iy, 0, win32::MOUSEEVENTF_MOVE)]);
        }
    }

    fn scroll(&mut self, dx: f32, dy: f32) {
        // Windows smooth scroll in 1/120 WHEEL_DELTA steps.
        let (hx, hy) = self.scroll_carry.push(dx * 8.0, dy * 8.0);
        let mut batch = Vec::with_capacity(2);
        if hy != 0 {
            batch.push(Self::mouse(0, 0, hy as u32, win32::MOUSEEVENTF_WHEEL));
        }
        if hx != 0 {
            batch.push(Self::mouse(0, 0, hx as u32, win32::MOUSEEVENTF_HWHEEL));
        }
        Self::send(&batch);
    }

    fn button(&mut self, b: MouseButton, down: bool) {
        let (id, flag) = match (b, down) {
            (MouseButton::Left, true) => (0, win32::MOUSEEVENTF_LEFTDOWN),
            (MouseButton::Left, false) => (0, win32::MOUSEEVENTF_LEFTUP),
            (MouseButton::Right, true) => (1, win32::MOUSEEVENTF_RIGHTDOWN),
            (MouseButton::Right, false) => (1, win32::MOUSEEVENTF_RIGHTUP),
            (MouseButton::Middle, true) => (2, win32::MOUSEEVENTF_MIDDLEDOWN),
            (MouseButton::Middle, false) => (2, win32::MOUSEEVENTF_MIDDLEUP),
        };
        if down {
            self.held_buttons.insert(id);
        } else {
            self.held_buttons.remove(&id);
        }
        Self::send(&[Self::mouse(0, 0, 0, flag)]);
    }

    fn key(&mut self, hid: u16, down: bool) {
        if let Some(m) = keymap::lookup_hid(hid) {
            if down {
                self.held_keys.insert(hid);
            } else {
                self.held_keys.remove(&hid);
            }
            let flags = if down { 0 } else { win32::KEYEVENTF_KEYUP };
            Self::send(&[Self::kb(m.win_vk, m.win_scan, flags)]);
        }
    }

    fn text(&mut self, s: &str, back: u32) {
        let mut batch = Vec::new();
        for _ in 0..back {
            batch.push(Self::kb(0x08, 0x0E, 0));
            batch.push(Self::kb(0x08, 0x0E, win32::KEYEVENTF_KEYUP));
        }
        for unit in s.encode_utf16() {
            batch.push(Self::kb(0, unit, win32::KEYEVENTF_UNICODE));
            batch.push(Self::kb(
                0,
                unit,
                win32::KEYEVENTF_UNICODE | win32::KEYEVENTF_KEYUP,
            ));
        }
        Self::send(&batch);
    }

    fn media(&mut self, k: MediaKey) {
        let (vk, _, _) = keymap::media_codes(k);
        Self::send(&[Self::kb(vk, 0, 0), Self::kb(vk, 0, win32::KEYEVENTF_KEYUP)]);
    }

    fn zoom(&mut self, d: f32) {
        self.key(0xE0, true);
        self.scroll(0.0, d * 15.0);
        self.key(0xE0, false);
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
        self.carry.reset();
        self.scroll_carry.reset();
    }
}

#[cfg(not(target_os = "windows"))]
pub struct WindowsInput;

#[cfg(not(target_os = "windows"))]
impl WindowsInput {
    pub fn new() -> Result<Self, CoreError> {
        Err(CoreError::NotSupported)
    }
}

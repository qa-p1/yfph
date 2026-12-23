//! Low level hooks hear everything before any program does, and can keep it.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::ToUnicodeEx;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, VK_CAPITAL};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics,
    GetWindowThreadProcessId, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, LLMHF_INJECTED,
    MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_QUIT, WM_RBUTTONDOWN,
    WM_RBUTTONUP,
};
use yfph_core::model::MouseButton;

use super::{Capture, Got, Side};
use crate::input::keymap::HID_KEYMAP;

struct Ear {
    got: Sender<Got>,
    grabbed: Arc<AtomicBool>,
    held: Vec<u16>,
}

thread_local! {
    static EAR: RefCell<Option<Ear>> = const { RefCell::new(None) };
}

/// Tells what happened. True when this computer must not see it.
fn hear(f: impl FnOnce(&mut Ear, bool) -> Option<Got>) -> bool {
    EAR.with(|e| {
        let Ok(mut e) = e.try_borrow_mut() else {
            return false;
        };
        let Some(ear) = e.as_mut() else { return false };
        let grabbed = ear.grabbed.load(Ordering::Relaxed);
        if let Some(g) = f(ear, grabbed) {
            let _ = ear.got.send(g);
        }
        grabbed
    })
}

fn moved(at: POINT, grabbed: bool) -> Got {
    let mut now = POINT::default();
    // SAFETY: `now` is ours, and the rest only reads numbers of the system.
    let (x, y, w, h) = unsafe {
        let _ = GetCursorPos(&mut now);
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    // The place that is told goes over the side of the screen, while the pointer stops there.
    let side = if at.x < x {
        Some(Side::Left)
    } else if at.x >= x + w {
        Some(Side::Right)
    } else {
        None
    };
    Got::Move {
        dx: (at.x - now.x) as f32,
        dy: (at.y - now.y) as f32,
        out: side
            .filter(|_| !grabbed)
            .map(|s| (s, ((at.y - y) as f32 / h.max(1) as f32).clamp(0.0, 1.0))),
    }
}

unsafe extern "system" fn mouse(code: i32, what: WPARAM, info: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for this hook Windows gives a pointer to this structure.
        let m = unsafe { &*(info.0 as *const MSLLHOOKSTRUCT) };
        let button = |b, down| Some(Got::Button { b, down });
        // The wheel turns in steps of 120, which are 15 points.
        let wheel = f32::from((m.mouseData >> 16) as i16) / 8.0;
        // What yfph itself moves here, as for the touchpad of a phone, stays here.
        if m.flags & LLMHF_INJECTED == 0
            && hear(|_, grabbed| match what.0 as u32 {
                WM_MOUSEMOVE => Some(moved(m.pt, grabbed)),
                WM_LBUTTONDOWN => button(MouseButton::Left, true),
                WM_LBUTTONUP => button(MouseButton::Left, false),
                WM_RBUTTONDOWN => button(MouseButton::Right, true),
                WM_RBUTTONUP => button(MouseButton::Right, false),
                WM_MBUTTONDOWN => button(MouseButton::Middle, true),
                WM_MBUTTONUP => button(MouseButton::Middle, false),
                WM_MOUSEWHEEL => Some(Got::Wheel { dx: 0.0, dy: wheel }),
                WM_MOUSEHWHEEL => Some(Got::Wheel {
                    dx: -wheel,
                    dy: 0.0,
                }),
                _ => None,
            })
        {
            return LRESULT(1);
        }
    }
    // SAFETY: passes on what came in.
    unsafe { CallNextHookEx(None, code, what, info) }
}

/// Which key it is, by its place on the keyboard.
fn usb_code(vk: u16, scan: u16, extended: bool) -> Option<u16> {
    // The keys of the number block and the arrows share their places.
    let far = |hid: u16| {
        matches!(
            hid,
            0x46 | 0x48..=0x52 | 0x54 | 0x58 | 0x65 | 0xE3 | 0xE4 | 0xE6 | 0xE7
        )
    };
    HID_KEYMAP
        .iter()
        .find(|m| m.win_scan == scan && far(m.hid) == extended)
        .or_else(|| HID_KEYMAP.iter().find(|m| m.win_vk == vk))
        .map(|m| m.hid)
}

/// What the key writes with the layout of the window in front.
fn written(vk: u32, scan: u32, held: &[u16]) -> Option<String> {
    let mut keys = [0u8; 256];
    for h in held {
        if let Some(m) = HID_KEYMAP.iter().find(|m| m.hid == *h) {
            keys[usize::from(m.win_vk) & 0xFF] = 0x80;
        }
    }
    for (all, any) in [
        (0x10, [0xA0, 0xA1]),
        (0x11, [0xA2, 0xA3]),
        (0x12, [0xA4, 0xA5]),
    ] {
        keys[all] = any.iter().map(|a| keys[*a as usize]).max().unwrap_or(0);
    }
    let mut out = [0u16; 8];
    // SAFETY: the lists are as long as Windows wants them. Flag 4 leaves the keyboard as it is.
    let n = unsafe {
        keys[usize::from(VK_CAPITAL.0)] = (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) as u8;
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None));
        ToUnicodeEx(vk, scan, &keys, &mut out, 4, Some(layout))
    };
    let n = usize::try_from(n).ok().filter(|n| *n > 0)?;
    let s = String::from_utf16(out.get(..n)?).ok()?;
    (!s.chars().any(char::is_control)).then_some(s)
}

unsafe extern "system" fn keyboard(code: i32, what: WPARAM, info: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: for this hook Windows gives a pointer to this structure.
        let k = unsafe { &*(info.0 as *const KBDLLHOOKSTRUCT) };
        if !k.flags.contains(LLKHF_INJECTED)
            && hear(|ear, _| {
                let hid = usb_code(
                    k.vkCode as u16,
                    k.scanCode as u16,
                    k.flags.contains(LLKHF_EXTENDED),
                )?;
                let down = !k.flags.contains(LLKHF_UP);
                ear.held.retain(|h| *h != hid);
                let text = down
                    .then(|| written(k.vkCode, k.scanCode, &ear.held))
                    .flatten();
                if down {
                    ear.held.push(hid);
                }
                Some(Got::Key {
                    code: hid,
                    down,
                    text,
                })
            })
        {
            return LRESULT(1);
        }
    }
    // SAFETY: passes on what came in.
    unsafe { CallNextHookEx(None, code, what, info) }
}

pub struct Hooks {
    thread: u32,
    grabbed: Arc<AtomicBool>,
}

impl Hooks {
    pub fn new(got: Sender<Got>) -> Self {
        let grabbed = Arc::new(AtomicBool::new(false));
        let (ready, id) = std::sync::mpsc::channel();
        let ear = Ear {
            got,
            grabbed: Arc::clone(&grabbed),
            held: Vec::new(),
        };
        std::thread::spawn(move || {
            EAR.with(|e| *e.borrow_mut() = Some(ear));
            let mut msg = MSG::default();
            // SAFETY: both hooks are plain functions of this program and are taken away again by
            // the same thread, which has to look for messages all the time.
            unsafe {
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let hooks = [
                    SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0),
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0),
                ];
                let _ = ready.send(GetCurrentThreadId());
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                for h in hooks.into_iter().flatten() {
                    let _ = UnhookWindowsHookEx(h);
                }
            }
        });
        Self {
            thread: id.recv().unwrap_or(0),
            grabbed,
        }
    }
}

impl Capture for Hooks {
    fn grab(&mut self, on: bool) {
        self.grabbed.store(on, Ordering::Relaxed);
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: only a number is sent.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

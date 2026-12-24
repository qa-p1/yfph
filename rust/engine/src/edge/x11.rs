//! Raw events of XInput 2 tell everything the mouse and keyboard do. A grab keeps it from others.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use x11rb::connection::Connection;
use x11rb::protocol::xinput::{self, ConnectionExt as _, KeyEventFlags, XIEventMask};
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateGCAux, CreateWindowAux, EventMask, GrabMode, GrabStatus, WindowClass,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::{CURRENT_TIME, NONE};
use yfph_core::model::MouseButton;

use super::{Capture, Got, Side};
use crate::input::keymap::HID_KEYMAP;

struct Keys {
    first: u8,
    per: usize,
    syms: Vec<u32>,
}

impl Keys {
    fn read(x: &RustConnection) -> Option<Self> {
        let (a, b) = (x.setup().min_keycode, x.setup().max_keycode);
        let m = x.get_keyboard_mapping(a, b - a + 1).ok()?.reply().ok()?;
        Some(Self {
            first: a,
            per: usize::from(m.keysyms_per_keycode),
            syms: m.keysyms,
        })
    }

    /// What the key writes. `level` counts Shift as 1 and AltGr as 4.
    fn text(&self, code: u8, shift: bool, altgr: bool, caps: bool) -> Option<String> {
        let row = usize::from(code.checked_sub(self.first)?) * self.per;
        let row = self.syms.get(row..row + self.per)?;
        let at = usize::from(shift) + if altgr { 4 } else { 0 };
        let sym = *row.get(at).filter(|s| **s != 0).or_else(|| row.first())?;
        let c = xkeysym::Keysym::new(sym).key_char()?;
        if c.is_control() {
            return None;
        }
        Some(if caps && c.is_alphabetic() {
            if shift {
                c.to_lowercase().collect()
            } else {
                c.to_uppercase().collect()
            }
        } else {
            c.to_string()
        })
    }
}

pub struct Grab {
    /// Hears. The server does not tell raw events to the one who grabs, so that is another one.
    x: Arc<RustConnection>,
    hold: RustConnection,
    root: u32,
    cursor: u32,
    grabbed: Arc<AtomicBool>,
    end: Arc<AtomicBool>,
    win: u32,
}

fn button(n: u32) -> Option<MouseButton> {
    match n {
        1 => Some(MouseButton::Left),
        2 => Some(MouseButton::Middle),
        3 => Some(MouseButton::Right),
        _ => None,
    }
}

/// How far the mouse moved: the first two axes of the event.
fn delta(e: &xinput::RawMotionEvent) -> (f32, f32) {
    let mut values = e.axisvalues.iter();
    let mut out = [0f32; 2];
    for axis in 0..32 {
        if e.valuator_mask
            .first()
            .is_some_and(|m| m & (1 << axis) != 0)
        {
            let v = values
                .next()
                .map(|v| v.integral as f32 + v.frac as f32 / 4_294_967_296.0);
            if let Some(o) = out.get_mut(axis) {
                *o = v.unwrap_or(0.0);
            }
        }
    }
    (out[0], out[1])
}

impl Grab {
    pub fn new(got: Sender<Got>) -> Option<Self> {
        let (x, n) = x11rb::connect(None).ok()?;
        let root = x.setup().roots.get(n)?.root;
        x.xinput_xi_query_version(2, 2).ok()?.reply().ok()?;
        let mask = xinput::EventMask {
            deviceid: xinput::Device::ALL_MASTER.into(),
            mask: vec![
                XIEventMask::RAW_MOTION
                    | XIEventMask::RAW_BUTTON_PRESS
                    | XIEventMask::RAW_BUTTON_RELEASE
                    | XIEventMask::RAW_KEY_PRESS
                    | XIEventMask::RAW_KEY_RELEASE,
            ],
        };
        x.xinput_xi_select_events(root, &[mask])
            .ok()?
            .check()
            .ok()?;
        let (hold, _) = x11rb::connect(None).ok()?;
        // A pointer of nothing: the real one stands still while another device has the mouse.
        let (pix, cursor, gc, win) = (
            hold.generate_id().ok()?,
            hold.generate_id().ok()?,
            hold.generate_id().ok()?,
            hold.generate_id().ok()?,
        );
        hold.create_pixmap(1, pix, root, 1, 1).ok()?;
        hold.create_gc(gc, pix, &CreateGCAux::new().foreground(0))
            .ok()?;
        hold.poly_fill_rectangle(
            pix,
            gc,
            &[x11rb::protocol::xproto::Rectangle {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            }],
        )
        .ok()?;
        hold.create_cursor(cursor, pix, pix, 0, 0, 0, 0, 0, 0, 0, 0)
            .ok()?;
        hold.create_window(
            0,
            win,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new(),
        )
        .ok()?;
        hold.flush().ok()?;
        let keys = Keys::read(&x)?;
        let x = Arc::new(x);
        let grabbed = Arc::new(AtomicBool::new(false));
        let end = Arc::new(AtomicBool::new(false));
        let (x2, grabbed2, end2) = (Arc::clone(&x), Arc::clone(&grabbed), Arc::clone(&end));
        std::thread::spawn(move || {
            hear(&x2, root, keys, &grabbed2, &end2, &got);
        });
        Some(Self {
            x,
            hold,
            root,
            cursor,
            grabbed,
            end,
            win,
        })
    }
}

fn hear(
    x: &RustConnection,
    root: u32,
    mut keys: Keys,
    grabbed: &AtomicBool,
    end: &AtomicBool,
    got: &Sender<Got>,
) {
    let (mut shift, mut altgr, mut caps) = (false, false, false);
    while let Ok(e) = x.wait_for_event() {
        if end.load(Ordering::Relaxed) {
            return;
        }
        let g = match e {
            Event::XinputRawMotion(m) => {
                let (dx, dy) = delta(&m);
                let mut out = None;
                if dx != 0.0 && !grabbed.load(Ordering::Relaxed) {
                    let at = x.query_pointer(root).ok().and_then(|c| c.reply().ok());
                    let size = x.get_geometry(root).ok().and_then(|c| c.reply().ok());
                    if let (Some(at), Some(size)) = (at, size) {
                        let side = if at.root_x <= 0 && dx < 0.0 {
                            Some(Side::Left)
                        } else if i32::from(at.root_x) >= i32::from(size.width) - 1 && dx > 0.0 {
                            Some(Side::Right)
                        } else {
                            None
                        };
                        out =
                            side.map(|s| (s, f32::from(at.root_y) / f32::from(size.height.max(1))));
                    }
                }
                Got::Move { dx, dy, out }
            }
            Event::XinputRawButtonPress(b) => match (button(b.detail), b.detail) {
                (Some(b), _) => Got::Button { b, down: true },
                // The wheel is four buttons here. One step is 15 points.
                (_, 4) => Got::Wheel { dx: 0.0, dy: 15.0 },
                (_, 5) => Got::Wheel { dx: 0.0, dy: -15.0 },
                (_, 6) => Got::Wheel { dx: 15.0, dy: 0.0 },
                (_, 7) => Got::Wheel { dx: -15.0, dy: 0.0 },
                _ => continue,
            },
            Event::XinputRawButtonRelease(b) => match button(b.detail) {
                Some(b) => Got::Button { b, down: false },
                None => continue,
            },
            Event::XinputRawKeyPress(k) | Event::XinputRawKeyRelease(k) => {
                let down = k.event_type == xinput::RAW_KEY_PRESS_EVENT;
                let ev = k.detail.saturating_sub(8);
                let Some(m) = HID_KEYMAP.iter().find(|m| u32::from(m.linux_evdev) == ev) else {
                    continue;
                };
                match m.hid {
                    225 | 229 => shift = down,
                    230 => altgr = down,
                    0x39 if down && !k.flags.contains(KeyEventFlags::KEY_REPEAT) => {
                        caps = !caps;
                    }
                    _ => {}
                }
                let text = (down)
                    .then(|| keys.text(k.detail as u8, shift, altgr, caps))
                    .flatten();
                Got::Key {
                    code: m.hid,
                    down,
                    text,
                }
            }
            Event::MappingNotify(_) => {
                if let Some(k) = Keys::read(x) {
                    keys = k;
                }
                continue;
            }
            _ => continue,
        };
        if got.send(g).is_err() {
            return;
        }
    }
}

impl Capture for Grab {
    fn grab(&mut self, on: bool) {
        self.grabbed.store(on, Ordering::Relaxed);
        if !on {
            let _ = self.hold.ungrab_pointer(CURRENT_TIME);
            let _ = self.hold.ungrab_keyboard(CURRENT_TIME);
            let _ = self.hold.flush();
            return;
        }
        // Another program may hold them for a moment, such as an open menu.
        for _ in 0..20 {
            let p = self
                .hold
                .grab_pointer(
                    false,
                    self.root,
                    EventMask::NO_EVENT,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                    NONE,
                    self.cursor,
                    CURRENT_TIME,
                )
                .ok()
                .and_then(|c| c.reply().ok());
            let k = self
                .hold
                .grab_keyboard(
                    false,
                    self.root,
                    CURRENT_TIME,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .ok()
                .and_then(|c| c.reply().ok());
            let good = |s: Option<GrabStatus>| s == Some(GrabStatus::SUCCESS);
            if good(p.map(|p| p.status)) && good(k.map(|k| k.status)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        log::warn!("edge: another program holds the mouse or keyboard");
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        self.grab(false);
        self.end.store(true, Ordering::Relaxed);
        // Wakes the thread, which waits for something to happen.
        let e = x11rb::protocol::xproto::ClientMessageEvent::new(32, self.win, 1u32, [0u32; 5]);
        let _ = self.x.send_event(false, self.win, EventMask::NO_EVENT, e);
        let _ = self.x.flush();
    }
}

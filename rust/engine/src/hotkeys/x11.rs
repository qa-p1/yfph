//! Grabbed keys on an X11 desktop.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, GrabMode, ModMask};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use super::{split, Fired, Hotkeys, Want, TAKEN};
use crate::input::keymap::lookup_hid;

/// Caps lock and num lock are on or off, and the keys work anyway.
const LOCKS: [u16; 4] = [0, 1 << 1, 1 << 4, (1 << 1) | (1 << 4)];

type Live = Arc<Mutex<Vec<(u8, u16, String)>>>;

pub struct Keys {
    x: Arc<RustConnection>,
    root: u32,
    live: Live,
}

fn mask(mods: u8) -> u16 {
    [(1, 1 << 2), (2, 1 << 0), (4, 1 << 3), (8, 1 << 6)]
        .into_iter()
        .filter(|(bit, _)| mods & bit != 0)
        .fold(0, |m, (_, v)| m | v)
}

impl Keys {
    pub fn new(fired: Fired) -> Option<Self> {
        let (x, screen) = x11rb::connect(None).ok()?;
        let root = x.setup().roots.get(screen)?.root;
        let x = Arc::new(x);
        let live = Live::default();
        let (x2, live2) = (Arc::clone(&x), Arc::clone(&live));
        std::thread::spawn(move || {
            let mut down = None;
            while let Ok(e) = x2.wait_for_event() {
                match e {
                    Event::KeyPress(k) => {
                        // Held keys come again and again.
                        if down.replace(k.detail) == Some(k.detail) {
                            continue;
                        }
                        let state = u16::from(k.state) & 0b100_1101;
                        let id = {
                            let g = live2.lock().unwrap_or_else(|e| e.into_inner());
                            g.iter()
                                .find(|(c, m, _)| *c == k.detail && *m == state)
                                .map(|(_, _, id)| id.clone())
                        };
                        if let Some(id) = id {
                            fired(&id);
                        }
                    }
                    Event::KeyRelease(k) if down == Some(k.detail) => down = None,
                    // Ours is the only client message: the end.
                    Event::ClientMessage(_) => return,
                    _ => {}
                }
            }
        });
        Some(Self { x, root, live })
    }

    fn clear(&self) {
        let mut g = self.live.lock().unwrap_or_else(|e| e.into_inner());
        for (code, m, _) in g.drain(..) {
            for l in LOCKS {
                let _ = self.x.ungrab_key(code, self.root, ModMask::from(m | l));
            }
        }
        let _ = self.x.flush();
    }
}

impl Hotkeys for Keys {
    fn set(&mut self, all: &[Want]) -> HashMap<String, String> {
        self.clear();
        let mut why = HashMap::new();
        for w in all {
            let Some((mods, key)) = split(&w.keys) else {
                continue;
            };
            let Some(k) = lookup_hid(key) else { continue };
            let Ok(code) = u8::try_from(k.linux_evdev + 8) else {
                continue;
            };
            let m = mask(mods);
            // Told before, so that the first press is not lost.
            self.live
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((code, m, w.id.clone()));
            let ok = LOCKS.iter().all(|l| {
                self.x
                    .grab_key(
                        false,
                        self.root,
                        ModMask::from(m | l),
                        code,
                        GrabMode::ASYNC,
                        GrabMode::ASYNC,
                    )
                    .is_ok_and(|c| c.check().is_ok())
            });
            if !ok {
                why.insert(w.id.clone(), TAKEN.to_owned());
            }
        }
        why
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.clear();
        // Wakes the thread, which waits for something to happen.
        let e = x11rb::protocol::xproto::ClientMessageEvent::new(32, self.root, 1u32, [0u32; 5]);
        if let Ok(w) = self.x.generate_id() {
            let _ = self.x.create_window(
                0,
                w,
                self.root,
                0,
                0,
                1,
                1,
                0,
                x11rb::protocol::xproto::WindowClass::INPUT_ONLY,
                0,
                &Default::default(),
            );
            let _ = self
                .x
                .send_event(false, w, x11rb::protocol::xproto::EventMask::NO_EVENT, e);
            let _ = self.x.flush();
        }
    }
}

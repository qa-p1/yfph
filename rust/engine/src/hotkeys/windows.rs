//! `RegisterHotKey` belongs to a thread, so there is one that does nothing else.

use std::collections::HashMap;
use std::sync::mpsc;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, PeekMessageW, PostThreadMessageW, MSG, PM_NOREMOVE, WM_APP, WM_HOTKEY, WM_QUIT,
};

use super::{split, Fired, Hotkeys, Want, TAKEN};
use crate::input::keymap::lookup_hid;

type Set = (Vec<Want>, mpsc::Sender<HashMap<String, String>>);

pub struct Keys {
    thread: u32,
    to: mpsc::Sender<Set>,
}

fn register(all: &[Want], live: &mut Vec<String>) -> HashMap<String, String> {
    for i in 0..live.len() {
        // SAFETY: this thread registered them.
        let _ = unsafe { UnregisterHotKey(None, i as i32 + 1) };
    }
    live.clear();
    let mut why = HashMap::new();
    for w in all {
        let Some((mods, key)) = split(&w.keys) else {
            continue;
        };
        let Some(k) = lookup_hid(key) else { continue };
        let mut m = MOD_NOREPEAT;
        for (bit, v) in [(1, MOD_CONTROL), (2, MOD_SHIFT), (4, MOD_ALT), (8, MOD_WIN)] {
            if mods & bit != 0 {
                m = HOT_KEY_MODIFIERS(m.0 | v.0);
            }
        }
        live.push(w.id.clone());
        // SAFETY: no window: the message comes to this thread.
        let ok = unsafe { RegisterHotKey(None, live.len() as i32, m, u32::from(k.win_vk)) };
        if ok.is_err() {
            why.insert(w.id.clone(), TAKEN.to_owned());
        }
    }
    why
}

impl Keys {
    pub fn new(fired: Fired) -> Self {
        let (to, asks) = mpsc::channel::<Set>();
        let (ready, id) = mpsc::channel();
        std::thread::spawn(move || {
            let mut msg = MSG::default();
            // SAFETY: the first look makes the queue of this thread, so that nothing sent is lost.
            unsafe {
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let _ = ready.send(GetCurrentThreadId());
            }
            let mut live: Vec<String> = Vec::new();
            // SAFETY: `msg` is ours. It ends at WM_QUIT or an error.
            while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                match msg.message {
                    WM_HOTKEY => {
                        if let Some(id) = live.get(msg.wParam.0.wrapping_sub(1)) {
                            fired(id);
                        }
                    }
                    WM_APP => {
                        while let Ok((all, answer)) = asks.try_recv() {
                            let _ = answer.send(register(&all, &mut live));
                        }
                    }
                    _ => {}
                }
            }
            register(&[], &mut live);
        });
        Self {
            thread: id.recv().unwrap_or(0),
            to,
        }
    }

    fn wake(&self, what: u32) {
        // SAFETY: only a number is sent.
        let _ = unsafe { PostThreadMessageW(self.thread, what, WPARAM(0), LPARAM(0)) };
    }
}

impl Hotkeys for Keys {
    fn set(&mut self, all: &[Want]) -> HashMap<String, String> {
        let (tx, rx) = mpsc::channel();
        if self.to.send((all.to_vec(), tx)).is_err() {
            return HashMap::new();
        }
        self.wake(WM_APP);
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .unwrap_or_default()
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.wake(WM_QUIT);
    }
}

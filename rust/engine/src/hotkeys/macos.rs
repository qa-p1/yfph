//! Carbon's hotkeys need the first thread of a program that behaves like an app. The engine is none,
//! so it starts itself once more as a small helper: a line with all keys goes in, ids come out.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSRunLoop};

use super::{split, Fired, Hotkeys, Want, TAKEN};
use crate::input::keymap::lookup_hid;

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct KeyId {
    signature: u32,
    id: u32,
}

type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    fn GetApplicationEventTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        types: *const EventType,
        user: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(
        code: u32,
        mods: u32,
        id: KeyId,
        target: *mut c_void,
        options: u32,
        out: *mut *mut c_void,
    ) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventParameter(
        event: *mut c_void,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> i32;
}

const fn code(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

extern "C" fn pressed(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    let mut id = KeyId::default();
    // SAFETY: `id` is as large as told and outlives the call.
    let ok = unsafe {
        GetEventParameter(
            event,
            code(b"----"),
            code(b"hkid"),
            std::ptr::null_mut(),
            size_of::<KeyId>(),
            std::ptr::null_mut(),
            std::ptr::from_mut(&mut id).cast(),
        )
    };
    if ok == 0 {
        let mut out = std::io::stdout();
        let _ = writeln!(out, "fired {}", id.id);
        let _ = out.flush();
    }
    0
}

/// The helper itself. Every line is a list of `mods:key`, and the answer names those that are
/// taken by their place.
pub fn run() -> i32 {
    let Some(main) = MainThreadMarker::new() else {
        return 1;
    };
    let app = NSApplication::sharedApplication(main);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.finishLaunching();
    let kind = EventType {
        class: code(b"keyb"),
        kind: 5,
    };
    // SAFETY: the handler is a plain function that lives as long as the program.
    let target = unsafe {
        let t = GetApplicationEventTarget();
        InstallEventHandler(
            t,
            pressed,
            1,
            &kind,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        t
    };
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { return };
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    let mut live: Vec<*mut c_void> = Vec::new();
    loop {
        let soon = NSDate::dateWithTimeIntervalSinceNow(0.2);
        // SAFETY: the mode is a constant of the system.
        unsafe { NSRunLoop::currentRunLoop().runMode_beforeDate(NSDefaultRunLoopMode, &soon) };
        if let Some(e) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
            objc2_app_kit::NSEventMask::Any,
            None,
            // SAFETY: as above.
            unsafe { NSDefaultRunLoopMode },
            true,
        ) {
            app.sendEvent(&e);
        }
        let line = match lines.try_recv() {
            Ok(l) => l,
            Err(mpsc::TryRecvError::Empty) => continue,
            Err(mpsc::TryRecvError::Disconnected) => return 0,
        };
        for k in live.drain(..) {
            // SAFETY: registered below and not taken away yet.
            unsafe { UnregisterEventHotKey(k) };
        }
        let mut taken = Vec::new();
        for (i, w) in line.split_whitespace().enumerate() {
            let Some((m, k)) = w
                .split_once(':')
                .and_then(|(m, k)| Some((m.parse::<u32>().ok()?, k.parse::<u32>().ok()?)))
            else {
                continue;
            };
            let id = KeyId {
                signature: code(b"yfph"),
                id: i as u32,
            };
            let mut key = std::ptr::null_mut();
            // SAFETY: `key` outlives the call.
            if unsafe { RegisterEventHotKey(k, m, id, target, 0, &mut key) } == 0 {
                live.push(key);
            } else {
                taken.push(i.to_string());
            }
        }
        println!("taken {}", taken.join(" "));
        let _ = std::io::stdout().flush();
    }
}

pub struct Keys {
    fired: Fired,
    program: PathBuf,
    child: Option<(Child, ChildStdin, mpsc::Receiver<Vec<usize>>)>,
    ids: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Keys {
    pub fn new(fired: Fired, program: PathBuf) -> Self {
        Self {
            fired,
            program,
            child: None,
            ids: Default::default(),
        }
    }

    fn start(&mut self) -> Option<()> {
        let mut child = Command::new(&self.program)
            .arg("hotkeys")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let (to, from) = (child.stdin.take()?, child.stdout.take()?);
        let (tx, taken) = mpsc::channel();
        let (fired, ids) = (self.fired.clone(), self.ids.clone());
        std::thread::spawn(move || {
            for l in BufReader::new(from).lines().map_while(Result::ok) {
                let mut w = l.split_whitespace();
                match w.next() {
                    Some("fired") => {
                        let i = w.next().and_then(|i| i.parse::<usize>().ok());
                        let id = i.and_then(|i| {
                            let g = ids.lock().unwrap_or_else(|e| e.into_inner());
                            g.get(i).cloned()
                        });
                        if let Some(id) = id {
                            fired(&id);
                        }
                    }
                    Some("taken") => {
                        let _ = tx.send(w.filter_map(|i| i.parse().ok()).collect());
                    }
                    _ => {}
                }
            }
        });
        self.child = Some((child, to, taken));
        Some(())
    }
}

impl Hotkeys for Keys {
    fn set(&mut self, all: &[Want]) -> HashMap<String, String> {
        let mut ids = Vec::new();
        let mut line = String::new();
        for w in all {
            let Some((mods, key)) = split(&w.keys) else {
                continue;
            };
            let Some(k) = lookup_hid(key) else { continue };
            // Control, Shift, Option and Command, as Carbon counts them.
            let m = [(1, 0x1000), (2, 0x200), (4, 0x800), (8, 0x100)]
                .into_iter()
                .filter(|(b, _)| mods & b != 0)
                .fold(0, |m, (_, v)| m | v);
            line.push_str(&format!("{m}:{} ", k.mac_code));
            ids.push(w.id.clone());
        }
        if ids.is_empty() && self.child.is_none() {
            return HashMap::new();
        }
        *self.ids.lock().unwrap_or_else(|e| e.into_inner()) = ids.clone();
        // It may have been ended by somebody. Then it starts again.
        for _ in 0..2 {
            if self.child.is_none() && self.start().is_none() {
                break;
            }
            let Some((_, to, taken)) = &mut self.child else {
                break;
            };
            if writeln!(to, "{line}").and_then(|()| to.flush()).is_ok() {
                if let Ok(t) = taken.recv_timeout(Duration::from_secs(3)) {
                    return t
                        .into_iter()
                        .filter_map(|i| Some((ids.get(i)?.clone(), TAKEN.to_owned())))
                        .collect();
                }
            }
            self.child = None;
        }
        ids.into_iter()
            .map(|id| (id, "The keys could not be set.".to_owned()))
            .collect()
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        if let Some((mut child, to, _)) = self.child.take() {
            // Without anything to read it ends by itself.
            drop(to);
            let _ = child.wait();
        }
    }
}

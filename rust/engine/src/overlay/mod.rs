//! Laser, spotlight, magnifying glass and pen over the slides.
//!
//! The see-through window lives in a program of its own, `yfph-engine overlay`, because a Mac only
//! lets the first thread of a program have windows, and because a window that hangs must not stop
//! the engine. It is told what to show in lines on its input:
//!
//! `at X Y W H`, `laser X Y`, `spot X Y`, `lens X Y`, `hide`, `ink X Y NEW`, `clear`,
//! `still W H PATH`, `words {"old": ..., "now": ...}`. Places go from 0 to 1. It ends with its input.

#[cfg(target_os = "macos")]
mod macos;
pub mod paint;
#[cfg(target_os = "windows")]
mod windows;
pub mod words;
#[cfg(target_os = "linux")]
mod x11;

use std::io::{BufRead, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use crate::media::screen::Display;
use paint::{Paint, Pointer, Still};

/// The place on the desktop that the window covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

/// Does what one line says. False when it is not known.
pub fn follow(p: &mut Paint, line: &str) -> bool {
    let mut words = line.split(' ');
    let what = words.next().unwrap_or_default();
    let mut num = || words.next().and_then(|w| w.parse::<f32>().ok());
    let pointer = match what {
        "laser" => Pointer::Laser,
        "spot" => Pointer::Spotlight,
        "lens" => Pointer::Lens,
        "hide" => {
            p.point(None);
            return true;
        }
        "clear" => {
            p.clear_ink();
            return true;
        }
        "ink" => {
            let (Some(x), Some(y), Some(new)) = (num(), num(), num()) else {
                return false;
            };
            p.draw(x, y, new != 0.0);
            return true;
        }
        "words" => {
            let v: serde_json::Value = line
                .split_once(' ')
                .and_then(|(_, v)| serde_json::from_str(v).ok())
                .unwrap_or_default();
            let part = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
            p.set_words(&part("old"), &part("now"));
            return true;
        }
        "still" => {
            let (Some(w), Some(h)) = (num(), num()) else {
                return false;
            };
            let path = words.collect::<Vec<_>>().join(" ");
            let (w, h) = (w as usize, h as usize);
            let rgb = std::fs::read(&path).unwrap_or_default();
            // It was only for us.
            let _ = std::fs::remove_file(path);
            if w == 0 || rgb.len() != w * h * 3 {
                return false;
            }
            p.set_still(Still { w, h, rgb });
            return true;
        }
        _ => return false,
    };
    let (Some(x), Some(y)) = (num(), num()) else {
        return false;
    };
    p.point(Some((pointer, x, y)));
    true
}

/// Waits a little for lines and follows all that are there. False when no more will come.
fn follow_all(p: &mut Paint, lines: &Receiver<String>, wait: Duration) -> bool {
    match lines.recv_timeout(wait) {
        Ok(l) => {
            follow(p, &l);
            while let Ok(l) = lines.try_recv() {
                follow(p, &l);
            }
            true
        }
        Err(RecvTimeoutError::Timeout) => true,
        Err(RecvTimeoutError::Disconnected) => false,
    }
}

/// The program itself. Exit code 2: this desktop has no see-through windows.
pub fn run() -> i32 {
    let mut first = String::new();
    let input = std::io::stdin();
    if input.lock().read_line(&mut first).is_err() {
        return 1;
    }
    let n: Vec<i32> = first
        .split_whitespace()
        .skip(1)
        .filter_map(|w| w.parse().ok())
        .collect();
    let [x, y, w, h] = n[..] else { return 1 };
    let (Ok(w), Ok(h)) = (u32::try_from(w), u32::try_from(h)) else {
        return 1;
    };
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
        return 1;
    }
    let spot = Spot { x, y, w, h };
    let (tx, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { return };
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    let paint = Paint::new(w, h);
    #[cfg(target_os = "linux")]
    let done = x11::run(spot, paint, &lines);
    #[cfg(target_os = "windows")]
    let done = windows::run(spot, paint, &lines);
    #[cfg(target_os = "macos")]
    let done = macos::run(spot, paint, &lines);
    #[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
    let done = {
        let _ = (spot, paint, lines);
        Err("not on this system".to_owned())
    };
    match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("overlay: {e}");
            2
        }
    }
}

/// The program from the side of the engine. It ends when this is dropped.
pub struct Overlay {
    child: Child,
    to: Option<ChildStdin>,
    pub display: Display,
}

impl Overlay {
    pub fn open(program: &Path, display: &Display) -> std::io::Result<Self> {
        let d = display;
        let at = format!("at {} {} {} {}", d.x, d.y, d.width, d.height);
        Self::start(program, display, &at)
    }

    /// Only over the lower part of the screen, for captions.
    pub fn below(program: &Path, display: &Display) -> std::io::Result<Self> {
        let d = display;
        let h = (d.height / 5).max(120).min(d.height);
        let up = d.height / 14;
        let y = d.y + d.height.saturating_sub(h + up) as i32;
        let at = format!("at {} {y} {} {h}", d.x, d.width);
        Self::start(program, display, &at)
    }

    fn start(program: &Path, display: &Display, at: &str) -> std::io::Result<Self> {
        let mut cmd = Command::new(program);
        cmd.arg("overlay")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: otherwise a black window flashes up.
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn()?;
        let mut me = Self {
            to: child.stdin.take(),
            child,
            display: display.clone(),
        };
        me.say(at);
        Ok(me)
    }

    /// False when it is not there any more.
    pub fn say(&mut self, line: &str) -> bool {
        self.to
            .as_mut()
            .is_some_and(|t| writeln!(t, "{line}").and_then(|()| t.flush()).is_ok())
    }

    /// Why it ended: 2 means that this desktop cannot do it. None while it runs.
    pub fn ended(&mut self) -> Option<i32> {
        self.child
            .try_wait()
            .ok()
            .flatten()
            .map(|s| s.code().unwrap_or(1))
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.to = None;
        for _ in 0..20 {
            if self.ended().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_followed() {
        let mut p = Paint::new(64, 36);
        for l in [
            "laser 0.5 0.5",
            "hide",
            "ink 0.1 0.1 1",
            "ink 0.2 0.1 0",
            "clear",
            r#"words {"old":"Hello.","now":""}"#,
            "words {}",
        ] {
            assert!(follow(&mut p, l), "{l}");
        }
        for l in [
            "",
            "laser",
            "laser a b",
            "ink 1 1",
            "still 2 2 /nowhere",
            "dance",
        ] {
            assert!(!follow(&mut p, l), "{l}");
        }
        assert!(p.is_blank());
    }
}

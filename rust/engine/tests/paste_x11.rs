//! Text over the clipboard on a real X server (Xvfb), with `xclip` as the other program. Does nothing where they are missing.
#![cfg(target_os = "linux")]

use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use yfph_engine::input::paste::Paste;

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn on_it() -> String {
    let out = Command::new("xclip")
        .args(["-o", "-selection", "clipboard"])
        .output();
    String::from_utf8(out.unwrap().stdout).unwrap()
}

#[test]
fn letters_go_over_the_clipboard_and_it_gets_back_what_it_had() {
    let name = format!(":{}", 1_000 + std::process::id() % 700);
    let args = [name.as_str(), "-nolisten", "tcp", "-noreset"];
    let quiet = || {
        Command::new("xclip")
            .arg("-version")
            .stderr(Stdio::null())
            .status()
    };
    let Ok(child) = Command::new("Xvfb")
        .args(args)
        .stderr(Stdio::null())
        .spawn()
    else {
        eprintln!("no Xvfb here, nothing tested");
        return;
    };
    let _server = Server(child);
    if quiet().is_err() {
        eprintln!("no xclip here, nothing tested");
        return;
    }
    std::env::set_var("DISPLAY", &name);
    std::env::remove_var("WAYLAND_DISPLAY");
    let end = Instant::now() + Duration::from_secs(10);
    let copied = || {
        let mut c = Command::new("xclip")
            .args(["-i", "-selection", "clipboard"])
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let _ = c.stdin.take().unwrap().write_all("my own words".as_bytes());
        c.wait().unwrap().success()
    };
    while !copied() {
        assert!(Instant::now() < end, "Xvfb did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut p = Paste::default();
    p.put("☕").unwrap();
    assert_eq!(on_it(), "☕");
    p.put("नमस्ते").unwrap();
    assert_eq!(on_it(), "नमस्ते");
    let end = Instant::now() + Duration::from_secs(5);
    while on_it() != "my own words" {
        assert!(Instant::now() < end, "{}", on_it());
        std::thread::sleep(Duration::from_millis(50));
    }
}

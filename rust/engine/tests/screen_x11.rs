//! The real X11 grabber on a real X server (Xvfb). Does nothing where there is none.
#![cfg(target_os = "linux")]

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use yfph_engine::media::screen::{
    displays, place_of, system_screen, to_frame, windows, ScreenSource,
};

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(c: &str, a: &[&str]) -> bool {
    Command::new(c)
        .args(a)
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[test]
fn takes_the_screen_and_sees_changes() {
    let name = format!(":{}", 200 + std::process::id() % 700);
    let Ok(child) = Command::new("Xvfb")
        .args([
            &name,
            "-screen",
            "0",
            "1281x721x24",
            "-nolisten",
            "tcp",
            "-noreset",
        ])
        .stderr(Stdio::null())
        .spawn()
    else {
        eprintln!("no Xvfb here, nothing tested");
        return;
    };
    let _server = Server(child);
    std::env::set_var("DISPLAY", &name);
    std::env::remove_var("WAYLAND_DISPLAY");
    let end = Instant::now() + Duration::from_secs(10);
    while displays().is_empty() {
        assert!(Instant::now() < end, "Xvfb did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    let d = &displays()[0];
    assert_eq!((d.width, d.height, d.main), (1281, 721, true));
    let p = place_of(&ScreenSource::default()).expect("place");
    assert!((p.w - 1.0).abs() < 1e-9 && p.x == 0.0);
    assert!(windows().is_empty());

    let mut g = system_screen(&ScreenSource::default()).expect("open");
    let mut last = None;
    let mut look = |wait| {
        let r = g.next(Duration::from_millis(wait), &mut |p| {
            last = to_frame(&p, 2_880, 1)
        });
        (r.expect("next"), last.clone().expect("a picture"))
    };
    let (new, f) = look(1_000);
    assert!(new);
    assert_eq!((f.width, f.height), (1_280, 720));
    // The pointer is in the middle and is drawn into the picture.
    let middle: Vec<u8> = (352..376)
        .flat_map(|y| f.y[y * 1_280 + 632..][..24].to_vec())
        .collect();
    assert!(middle.iter().any(|&v| v != middle[0]), "no pointer");

    if run("xdotool", &["mousemove", "100", "100"]) {
        while look(100).0 {}
        assert!(!look(150).0, "a still screen sends nothing");
        assert!(run("xdotool", &["mousemove", "900", "300"]));
        assert!(look(1_000).0, "a moved pointer is a new picture");
    }
    if run("xsetroot", &["-solid", "#ff0000"]) {
        let (new, f) = look(1_000);
        assert!(new);
        assert!((80..85).contains(&f.y[0]), "red is {}", f.y[0]);
    }
    assert!(system_screen(&ScreenSource::Window("12345".into())).is_err());
    assert!(system_screen(&ScreenSource::Display("gone".into())).is_err());
}

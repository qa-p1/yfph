//! The see-through window for real, on every system that the tests run on.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

#[test]
fn it_shows_and_ends_with_its_input() {
    let mut c = Command::new(env!("CARGO_BIN_EXE_yfph-engine"))
        .arg("overlay")
        .stdin(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start");
    let mut to = c.stdin.take().expect("input");
    let mut ok = true;
    for l in [
        "at 0 0 640 400",
        "laser 0.5 0.5",
        "laser 0.6 0.5",
        "spot 0.4 0.4",
        "ink 0.1 0.1 1",
        "ink 0.9 0.9 0",
        "hide",
        "clear",
        "laser 0.2 0.2",
    ] {
        ok &= writeln!(to, "{l}").and_then(|()| to.flush()).is_ok();
        std::thread::sleep(Duration::from_millis(60));
    }
    drop(to);
    let code = c.wait().expect("end").code();
    // Machines that test Linux have no desktop. There it has to say so.
    if cfg!(target_os = "linux") && code == Some(2) {
        return;
    }
    assert!(ok);
    assert_eq!(code, Some(0));
}

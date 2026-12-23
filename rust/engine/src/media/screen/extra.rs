//! An extra screen that exists only for a phone. It goes away when [`Extra`] is dropped.

use std::any::Any;
use std::sync::Arc;

use yfph_core::model::{AppFailure, FailureCode};

use super::ScreenSource;

pub struct Extra {
    pub source: ScreenSource,
    /// Dropping it takes the screen away.
    pub keep: Box<dyn Any + Send>,
}

/// Makes a screen of this size. Slow: call it from a thread.
pub type OpenExtra = Arc<dyn Fn(u32, u32) -> Result<Extra, AppFailure> + Send + Sync>;

#[cfg_attr(target_os = "macos", allow(dead_code))]
fn cannot(why: &str) -> AppFailure {
    AppFailure::new(FailureCode::NotSupported, why, None)
}

pub fn system_extra(width: u32, height: u32) -> Result<Extra, AppFailure> {
    let (width, height) = (width.clamp(640, 3_840) & !1, height.clamp(480, 2_880) & !1);
    #[cfg(target_os = "linux")]
    {
        linux(width, height)
    }
    #[cfg(target_os = "windows")]
    {
        windows(width, height)
    }
    #[cfg(target_os = "macos")]
    {
        super::macos::extra(width, height).ok_or_else(|| {
            AppFailure::new(
                FailureCode::NotSupported,
                "This version of macOS does not let apps add a screen. Mirror a screen instead.",
                None,
            )
        })
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (width, height);
        Err(cannot("This system cannot add a screen."))
    }
}

#[cfg(target_os = "linux")]
fn linux(width: u32, height: u32) -> Result<Extra, AppFailure> {
    use std::process::Command;

    struct Undo(&'static str, Vec<String>);
    impl Drop for Undo {
        fn drop(&mut self) {
            let _ = Command::new(self.0).args(&self.1).output();
        }
    }
    let ok = |c: &str, a: &[&str]| {
        Command::new(c)
            .args(a)
            .output()
            .is_ok_and(|o| o.status.success())
    };
    if !super::linux::on_wayland() {
        return Err(cannot(
            "This desktop runs on X11, which cannot add a screen. Mirror a screen instead, or sign in with Wayland.",
        ));
    }
    let source = ScreenSource::Display(super::wayland::EXTRA.to_owned());
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        // One that a crash left behind.
        ok("hyprctl", &["output", "remove", "yfph"]);
        if !ok("hyprctl", &["output", "create", "headless", "yfph"]) {
            return Err(cannot("Hyprland did not add a screen."));
        }
        let mode = format!("yfph,{width}x{height}@60,auto,1");
        ok("hyprctl", &["keyword", "monitor", &mode]);
        return Ok(Extra {
            source,
            keep: Box::new(Undo(
                "hyprctl",
                ["output", "remove", "yfph"].map(str::to_owned).to_vec(),
            )),
        });
    }
    if std::env::var_os("SWAYSOCK").is_some() {
        let outputs = || -> Vec<String> {
            Command::new("swaymsg")
                .args(["-r", "-t", "get_outputs"])
                .output()
                .ok()
                .and_then(|o| serde_json::from_slice::<Vec<serde_json::Value>>(&o.stdout).ok())
                .unwrap_or_default()
                .iter()
                .filter_map(|v| v.get("name")?.as_str().map(str::to_owned))
                .collect()
        };
        let before = outputs();
        ok("swaymsg", &["create_output"]);
        let new = outputs()
            .into_iter()
            .find(|n| !before.contains(n))
            .ok_or_else(|| cannot("Sway did not add a screen."))?;
        ok(
            "swaymsg",
            &["output", &new, "resolution", &format!("{width}x{height}")],
        );
        return Ok(Extra {
            source,
            keep: Box::new(Undo(
                "swaymsg",
                vec!["output".to_owned(), new, "unplug".to_owned()],
            )),
        });
    }
    // GNOME and KDE make the screen themselves when the portal is asked for one.
    Ok(Extra {
        source,
        keep: Box::new(()),
    })
}

/// The free Virtual Display Driver listens on this pipe and takes one command for each connection.
#[cfg(target_os = "windows")]
const PIPE: &str = r"\\.\pipe\MTTVirtualDisplayPipe";

/// Whether the driver for extra screens is there and answers.
#[cfg(target_os = "windows")]
pub fn driver_ready() -> bool {
    tell_driver("PING")
}

#[cfg(target_os = "windows")]
fn tell_driver(what: &str) -> bool {
    use std::io::{Read, Write};
    for _ in 0..10 {
        if let Ok(mut p) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(PIPE)
        {
            let raw: Vec<u8> = what.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let sent = p.write_all(&raw).is_ok();
            // The driver closes its end when it is done.
            let _ = p.read(&mut [0u8; 256]);
            return sent;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

#[cfg(target_os = "windows")]
fn windows(width: u32, height: u32) -> Result<Extra, AppFailure> {
    use std::sync::Mutex;
    use std::time::Duration;

    /// How many extra screens there are now.
    static COUNT: Mutex<u32> = Mutex::new(0);

    struct Undo;
    impl Drop for Undo {
        fn drop(&mut self) {
            let mut n = COUNT.lock().unwrap_or_else(|e| e.into_inner());
            *n = n.saturating_sub(1);
            tell_driver(&format!("SETDISPLAYCOUNT {n}"));
        }
    }
    if !driver_ready() {
        return Err(AppFailure::new(
            FailureCode::NeedsSetup,
            "Windows needs a free driver to add a screen. Set it up once on the computer.",
            None,
        ));
    }
    let ids = || -> Vec<String> { super::displays().into_iter().map(|d| d.id).collect() };
    let undo = {
        let mut n = COUNT.lock().unwrap_or_else(|e| e.into_inner());
        if *n == 0 && ids().len() > 1 {
            // Screens that a crash left behind.
            tell_driver("SETDISPLAYCOUNT 0");
            std::thread::sleep(Duration::from_millis(1_500));
        }
        let before = ids();
        *n += 1;
        tell_driver(&format!("SETDISPLAYCOUNT {n}"));
        drop(n);
        (Undo, before)
    };
    let (undo, before) = undo;
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(id) = ids().into_iter().find(|i| !before.contains(i)) {
            super::windows::set_size(&id, width, height);
            return Ok(Extra {
                source: ScreenSource::Display(id),
                keep: Box::new(undo),
            });
        }
    }
    Err(cannot("Windows did not show the new screen."))
}

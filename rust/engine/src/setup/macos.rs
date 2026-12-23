//! What a Mac wants once.

use std::path::{Path, PathBuf};
use std::process::Command;

use yfph_core::model::SetupState;

use super::{failed, not_yet, open, ready, Done, Step};

pub(super) const STEPS: &[Step] = &[
    Step {
        id: "input",
        title: "Pointer and keys",
        look: look_input,
        run: || {
            crate::input::macos::ask_accessibility();
            open(&format!("{PRIVACY}?Privacy_Accessibility"))
        },
        undo: || open(&format!("{PRIVACY}?Privacy_Accessibility")),
    },
    Step {
        id: "camera",
        title: "yfph Camera",
        look: look_camera,
        run: || open("https://obsproject.com/download"),
        undo: || Ok(()),
    },
    Step {
        id: "mic",
        title: "yfph Mic",
        look: look_mic,
        run: mic_on,
        undo: || as_admin(&format!("rm -rf '{DRIVER}'; {AGAIN}")),
    },
    Step {
        id: "screens",
        title: "Screens",
        look: look_screens,
        run: || {
            objc2_core_graphics::CGRequestScreenCaptureAccess();
            open(&format!("{PRIVACY}?Privacy_ScreenCapture"))
        },
        undo: || open(&format!("{PRIVACY}?Privacy_ScreenCapture")),
    },
];

const PRIVACY: &str = "x-apple.systempreferences:com.apple.preference.security";
const DRIVER: &str = "/Library/Audio/Plug-Ins/HAL/yfph.driver";
/// Starts the sound system again, so that it finds the driver.
const AGAIN: &str = "launchctl kickstart -kp system/com.apple.audio.coreaudiod";

fn look_input() -> (SetupState, String) {
    if crate::input::macos::is_accessibility_trusted() {
        ready("Phones can move the pointer and type.")
    } else {
        not_yet("Switch yfph on under Privacy and Security, Accessibility.")
    }
}

fn look_camera() -> (SetupState, String) {
    if crate::vcam::macos::has_camera() {
        return ready("Choose OBS Virtual Camera in your apps.");
    }
    if Path::new("/Applications/OBS.app").exists() {
        return not_yet("Open OBS once, press Start Virtual Camera and allow it. Then close OBS.");
    }
    not_yet("Apps see your phone through the camera of OBS, a free app. Install it first.")
}

fn look_mic() -> (SetupState, String) {
    if Path::new(DRIVER).exists() {
        ready("Choose yfph Mic as the microphone in your apps.")
    } else {
        not_yet("Adds a microphone called yfph Mic that every app can choose.")
    }
}

fn look_screens() -> (SetupState, String) {
    if objc2_core_graphics::CGPreflightScreenCaptureAccess() {
        ready("Phones can show the screens of this Mac.")
    } else {
        not_yet("Switch yfph on under Privacy and Security, Screen Recording.")
    }
}

/// The driver inside the app.
fn driver() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let near = exe.parent()?;
    [
        near.join("yfph.driver"),
        near.join("../Resources/yfph.driver"),
    ]
    .into_iter()
    .find(|p| p.is_dir())
}

fn mic_on() -> Done {
    let from = driver()
        .ok_or_else(|| failed("A part of yfph is missing: yfph.driver. Install yfph again."))?;
    let from = from.to_string_lossy().replace('\'', r"'\''");
    as_admin(&format!(
        "rm -rf '{DRIVER}'; cp -R '{from}' '{DRIVER}' && chown -R root:wheel '{DRIVER}' && \
         xattr -dr com.apple.quarantine '{DRIVER}'; {AGAIN}"
    ))
}

/// Runs a script as administrator. The Mac asks for the password.
fn as_admin(script: &str) -> Done {
    let script = script.replace('\\', r"\\").replace('"', "\\\"");
    let ask = format!("do shell script \"{script}\" with administrator privileges");
    let out = Command::new("osascript")
        .args(["-e", &ask])
        .output()
        .map_err(|e| failed(e.to_string()))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    log::warn!("setup: {said}");
    // -128: the person pressed Cancel.
    Err(failed(if said.contains("-128") {
        "Your Mac did not get the password. Try again."
    } else {
        "Your Mac could not do it. Try again."
    }))
}

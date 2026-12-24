//! What Linux wants once. Each step is one script, which the person allows with their password.

use std::path::Path;
use std::process::Command;

use yfph_core::model::SetupState;

use super::{failed, not_yet, ready, Done, Step};

pub(super) const STEPS: &[Step] = &[
    Step {
        id: "input",
        title: "Pointer and keys",
        look: look_input,
        run: || as_admin(INPUT_ON),
        undo: || as_admin(INPUT_OFF),
    },
    Step {
        id: "camera",
        title: "yfph Camera",
        look: look_camera,
        run: || as_admin(CAMERA_ON),
        undo: || as_admin(CAMERA_OFF),
    },
    Step {
        id: "mic",
        title: "yfph Mic",
        look: look_mic,
        run: || match look_mic() {
            (SetupState::Ok, _) => Ok(()),
            (_, why) => Err(failed(why)),
        },
        // It goes away by itself when yfph closes.
        undo: || Ok(()),
    },
];

/// Lets the person at this computer use the virtual keyboard, mouse and controller. `R` is empty,
/// or a folder in tests.
pub const INPUT_ON: &str = r#"set -e
mkdir -p "$R/etc/udev/rules.d" "$R/etc/modules-load.d"
echo 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' > "$R/etc/udev/rules.d/60-yfph.rules"
echo uinput > "$R/etc/modules-load.d/yfph-input.conf"
[ -n "$R" ] && exit 0
modprobe uinput || true
udevadm control --reload-rules
udevadm trigger --settle --action=change /dev/uinput
"#;
pub const INPUT_OFF: &str = r#"rm -f "$R/etc/udev/rules.d/60-yfph.rules" "$R/etc/modules-load.d/yfph-input.conf"
[ -n "$R" ] && exit 0
udevadm control --reload-rules
udevadm trigger --action=change /dev/uinput || true
"#;

/// Installs v4l2loopback if it is missing and gives it a camera called yfph Camera.
pub const CAMERA_ON: &str = r#"set -e
mkdir -p "$R/etc/modprobe.d" "$R/etc/modules-load.d"
if [ -z "$R" ] && ! modinfo v4l2loopback >/dev/null 2>&1; then
  if command -v apt-get >/dev/null; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update
    apt-get install -y v4l2loopback-dkms "linux-headers-$(uname -r)" || apt-get install -y v4l2loopback-dkms
  elif command -v pacman >/dev/null; then
    pacman -S --noconfirm --needed v4l2loopback-dkms
  elif command -v dnf >/dev/null; then
    dnf install -y v4l2loopback || dnf install -y akmod-v4l2loopback
  elif command -v zypper >/dev/null; then
    zypper --non-interactive install v4l2loopback-autoload || zypper --non-interactive install v4l2loopback-kmp-default
  else
    echo "Install v4l2loopback with your package manager, then try again." >&2
    exit 3
  fi
fi
echo 'options v4l2loopback devices=1 exclusive_caps=1 card_label="yfph Camera"' > "$R/etc/modprobe.d/yfph-camera.conf"
echo v4l2loopback > "$R/etc/modules-load.d/yfph-camera.conf"
[ -n "$R" ] && exit 0
if [ -d /sys/module/v4l2loopback ] && ! modprobe -r v4l2loopback; then
  # Another program uses one of its cameras, so ours is added beside it.
  v4l2loopback-ctl add -x 1 -n "yfph Camera" || {
    echo "Another program uses a virtual camera. Close it, then try again." >&2
    exit 3
  }
  exit 0
fi
if ! modprobe v4l2loopback; then
  echo "Secure Boot stopped the camera part. Restart, and allow the key that is shown (MOK)." >&2
  exit 3
fi
"#;
pub const CAMERA_OFF: &str = r#"rm -f "$R/etc/modprobe.d/yfph-camera.conf" "$R/etc/modules-load.d/yfph-camera.conf"
[ -n "$R" ] && exit 0
modprobe -r v4l2loopback 2>/dev/null || true
"#;

fn as_admin(script: &str) -> Done {
    let out = Command::new("pkexec")
        .args(["sh", "-c", &format!("R=\n{script}")])
        .output()
        .map_err(|_| failed("Your system cannot ask for the password: polkit is missing."))?;
    match out.status.code() {
        Some(0) => Ok(()),
        // The person closed the question, or nobody could ask it.
        Some(126 | 127) => Err(failed("Your computer did not get the password. Try again.")),
        _ => {
            let said = String::from_utf8_lossy(&out.stderr);
            let last = said.lines().rev().find(|l| !l.trim().is_empty());
            log::warn!("setup: {said}");
            Err(failed(last.unwrap_or("That did not work.").to_owned()))
        }
    }
}

fn look_input() -> (SetupState, String) {
    let open = std::fs::OpenOptions::new().write(true).open("/dev/uinput");
    if open.is_ok() {
        return ready("Phones can move the pointer and type.");
    }
    if Path::new("/etc/udev/rules.d/60-yfph.rules").exists() {
        let why = "Sign out and in again, so that your computer notices the change.";
        return (SetupState::Broken, why.to_owned());
    }
    not_yet("Lets phones move the pointer, type and be a game controller.")
}

fn look_camera() -> (SetupState, String) {
    let cams = std::fs::read_dir("/sys/devices/virtual/video4linux");
    let there = cams.into_iter().flatten().flatten().any(|e| {
        std::fs::read_to_string(e.path().join("name"))
            .is_ok_and(|n| n.to_lowercase().contains("yfph"))
    });
    if there {
        return ready("Choose yfph Camera in Zoom, Discord, OBS or your browser.");
    }
    if Path::new("/etc/modprobe.d/yfph-camera.conf").exists() {
        let why = "The camera is not there after the last start. Set it up again.";
        return (SetupState::Broken, why.to_owned());
    }
    not_yet("Adds a camera called yfph Camera that every app can choose.")
}

fn look_mic() -> (SetupState, String) {
    let there = Command::new("pactl")
        .arg("info")
        .output()
        .is_ok_and(|o| o.status.success());
    if there {
        ready("Choose yfph Mic as the microphone in your apps.")
    } else {
        not_yet("Install pactl (the package pulseaudio-utils or libpulse), then try again.")
    }
}

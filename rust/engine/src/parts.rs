//! The real camera, microphone, sound and controller of this computer, and where our files are.

use std::path::PathBuf;
use std::sync::Arc;

use yfph_core::model::{AppFailure, FailureCode};

use crate::gamepad::Pad;
use crate::media::host::Parts;
use crate::media::peer::PeerOptions;

/// The folder with sounds and backgrounds that ships with the app.
pub fn assets_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("YFPH_ASSETS") {
        return PathBuf::from(d);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let here = exe.parent().map(PathBuf::from).unwrap_or_default();
    let flutter = "flutter_assets/assets";
    let places = [
        here.join("data").join(flutter),
        here.join(flutter),
        here.join("../Frameworks/App.framework/Resources")
            .join(flutter),
        here.join("../Frameworks/App.framework/Versions/A/Resources")
            .join(flutter),
        // Running from the source folder.
        here.join("../../../assets"),
        here.join("../../../../assets"),
        PathBuf::from("assets"),
    ];
    places
        .iter()
        .find(|p| p.is_dir())
        .cloned()
        .unwrap_or_else(|| PathBuf::from("assets"))
}

/// Every model that ships with the app.
pub const MODELS: &[&str] = &[
    "body_points.onnx",
    "face.onnx",
    "face_moves.onnx",
    "face_points.onnx",
    "hand_points.onnx",
    "palm.onnx",
    "person.onnx",
    "person_wide.onnx",
    "sounds.onnx",
];

/// The models that look and listen. Only computers need them, so they lie beside the engine and not
/// among the files that phones get, too.
pub fn models_dir() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let here = exe.parent().map(PathBuf::from).unwrap_or_default();
    let places = [
        assets_dir().join("models"),
        here.join("models"),
        here.join("../Resources/models"),
    ];
    let there = places.iter().find(|p| p.is_dir());
    there.unwrap_or(&places[1]).clone()
}

pub fn system_parts() -> Parts {
    let assets = assets_dir();
    Parts {
        cam: Arc::new(crate::vcam::system_vcam),
        mic: Arc::new(crate::vmic::system_vmic),
        loopback: Arc::new(crate::media::loopback::system_loopback),
        pad: Arc::new(system_pad),
        screen: Arc::new(crate::media::screen::system_screen),
        extra: Arc::new(crate::media::screen::extra::system_extra),
        place: Arc::new(crate::media::screen::place_of),
        mic_used_by: Arc::new(crate::vmic::used_by),
        models: models_dir(),
        backgrounds: vec![assets.join("backgrounds")],
        sounds: assets.join("sounds"),
        peer: PeerOptions::default(),
    }
}

/// The game controller games see on this computer.
pub fn system_pad() -> Result<Box<dyn Pad>, AppFailure> {
    let setup = |why: String| AppFailure::new(FailureCode::NeedsSetup, why, None);
    // macOS has no way for apps to add a controller, so it plays as keys and mouse there.
    let keys = cfg!(not(any(target_os = "windows", target_os = "linux")))
        || crate::gamepad::AS_KEYS.load(std::sync::atomic::Ordering::Relaxed);
    if keys {
        return crate::input::system_input()
            .map(|i| Box::new(crate::gamepad::keys::KeyMapPad::new(i)) as Box<dyn Pad>)
            .map_err(|_| AppFailure::of(FailureCode::NoPermission));
    }
    #[cfg(target_os = "windows")]
    return crate::gamepad::windows::WindowsPad::open()
        .map(|p| Box::new(p) as Box<dyn Pad>)
        .map_err(setup);
    #[cfg(target_os = "linux")]
    return crate::gamepad::linux::LinuxPad::open()
        .map(|p| Box::new(p) as Box<dyn Pad>)
        .map_err(setup);
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    Err(setup(String::new()))
}

//! The sound of this computer: volume, speakers, the volume of each app and its own microphone.
//!
//! Every call may take some milliseconds, so call it from a thread.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(target_os = "windows")]
use windows as system;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppVolume {
    pub id: String,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
}

/// Something this computer can play through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub on: bool,
}

/// `Err` holds a plain sentence for people.
pub type Got<T> = Result<T, String>;

/// Volume from 0 to 1, and whether it is muted.
pub fn volume() -> Got<(f32, bool)> {
    system::volume()
}

pub fn set_volume(v: f32) -> Got<()> {
    system::set_volume(v.clamp(0.0, 1.0))
}

pub fn set_muted(muted: bool) -> Got<()> {
    system::set_muted(muted)
}

pub fn outputs() -> Got<Vec<Output>> {
    system::outputs()
}

pub fn use_output(id: &str) -> Got<()> {
    system::use_output(id)
}

/// Whether the computer's own microphone is muted. `None`: it has none.
pub fn mic_muted() -> Got<Option<bool>> {
    system::mic_muted()
}

pub fn set_mic_muted(muted: bool) -> Got<()> {
    system::set_mic_muted(muted)
}

/// Every app that plays something, one line for each app.
pub fn apps() -> Got<Vec<AppVolume>> {
    system::apps()
}

#[cfg(target_os = "macos")]
pub use system::mic_runs as mac_mic_runs;

pub fn set_app(id: &str, volume: f32, muted: bool) -> Got<()> {
    system::set_app(id, volume.clamp(0.0, 1.0), muted)
}

/// Runs a small system tool and gives back what it prints.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn tool(name: &str, args: &[&str]) -> Got<String> {
    let out = std::process::Command::new(name)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|_| format!("{name} is not installed on this computer."))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

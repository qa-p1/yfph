//! Windows WASAPI audio session per-app mixer backend (A4).

#[cfg(target_os = "windows")]
use crate::apps::mixer::AppVolume;

#[cfg(target_os = "windows")]
pub fn list_sessions() -> Vec<AppVolume> {
    Vec::new()
}

#[cfg(target_os = "windows")]
pub fn set_session(_id: &str, _volume: f32, _muted: bool) -> Result<(), String> {
    Ok(())
}

//! Per-app audio mixer and guest-mic mixing helpers with 20 Hz slider rate limiting (A4).

pub mod linux;
pub mod windows;

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppVolume {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    pub volume: f32,
    pub muted: bool,
}

/// Rate limiter ensuring slider drags send at most 20 volume changes per second (50 ms interval).
pub struct MixerRateLimiter {
    last_sent: Option<Instant>,
    min_gap: Duration,
}

impl Default for MixerRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl MixerRateLimiter {
    pub fn new() -> Self {
        Self {
            last_sent: None,
            min_gap: Duration::from_millis(50),
        }
    }

    pub fn allow(&mut self, now: Instant) -> bool {
        if let Some(prev) = self.last_sent {
            if now.duration_since(prev) < self.min_gap {
                return false;
            }
        }
        self.last_sent = Some(now);
        true
    }
}

/// Cross-platform per-app audio mixer (Windows sessions, Linux PulseAudio/PipeWire streams;
/// macOS reports `per_app_supported() == false` with a plain explanation).
pub struct Mixer;

impl Mixer {
    pub fn per_app_supported() -> bool {
        cfg!(any(target_os = "windows", target_os = "linux"))
    }

    pub fn unsupported_reason() -> Option<&'static str> {
        if cfg!(target_os = "macos") {
            Some("macOS only allows setting the main volume.")
        } else {
            None
        }
    }

    pub fn list() -> Vec<AppVolume> {
        #[cfg(target_os = "linux")]
        {
            linux::list_streams()
        }
        #[cfg(target_os = "windows")]
        {
            windows::list_sessions()
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            Vec::new()
        }
    }

    pub fn set(id: &str, volume: f32, muted: bool) -> Result<(), String> {
        let v = volume.clamp(0.0, 1.0);
        #[cfg(target_os = "linux")]
        {
            linux::set_stream(id, v, muted)
        }
        #[cfg(target_os = "windows")]
        {
            windows::set_session(id, v, muted)
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            let _ = (id, v, muted);
            Err("macOS only allows setting the main volume.".to_owned())
        }
    }
}

/// Mixes a primary microphone and a second phone's guest microphone cleanly into `out` (<= 0.98).
pub fn mix_guest_mic(
    primary: &[f32],
    primary_gain: f32,
    guest: &[f32],
    guest_gain: f32,
    out: &mut [f32],
) {
    let n = out.len().min(primary.len()).min(guest.len());
    for i in 0..n {
        let sum = primary[i] * primary_gain + guest[i] * guest_gain;
        out[i] = sum.clamp(-0.98, 0.98);
    }
}

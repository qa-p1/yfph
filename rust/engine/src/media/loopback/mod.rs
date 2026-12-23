//! Desktop audio loopback capture (48 kHz stereo) and crash-safe speaker mute restoration (A3).

pub mod linux;
pub mod macos;
pub mod windows;

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::media::MediaError;

/// System desktop audio loopback stream (`48 kHz stereo interleaved f32`).
pub trait Loopback: Send {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize;
    fn sample_rate(&self) -> u32 {
        48_000
    }
    /// True when the sound device went away and must be opened again.
    fn ended(&self) -> bool {
        false
    }
}

/// Opens this computer's sound. With `quiet`, its own speakers stay silent meanwhile.
pub fn system_loopback(quiet: bool) -> Result<Box<dyn Loopback>, MediaError> {
    #[cfg(target_os = "windows")]
    {
        windows::WindowsLoopback::open(quiet).map(|v| Box::new(v) as Box<dyn Loopback>)
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacOsLoopback::open(quiet).map(|v| Box::new(v) as Box<dyn Loopback>)
    }
    #[cfg(target_os = "linux")]
    {
        linux::LinuxLoopback::open(quiet).map(|v| Box::new(v) as Box<dyn Loopback>)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = quiet;
        Err(MediaError::NotSupported(
            "Desktop audio loopback is not supported on this OS.".to_owned(),
        ))
    }
}

/// Stereo test loopback preserving distinct Left and Right channels.
pub struct RecordingLoopback {
    samples: std::collections::VecDeque<f32>,
}

impl RecordingLoopback {
    pub fn from_stereo_interleaved(data: &[f32]) -> Self {
        Self {
            samples: data.iter().copied().collect(),
        }
    }
}

impl Loopback for RecordingLoopback {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        let mut n = 0;
        for slot in out.iter_mut() {
            if let Some(v) = self.samples.pop_front() {
                *slot = v;
                n += 1;
            } else {
                break;
            }
        }
        n
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedSpeakerState {
    volume: f64,
    muted: bool,
}

const MUTE_RESTORE_FILE: &str = "speaker_restore.json";

/// Persists the pre-mute PC speaker volume on disk before muting ("PC stays silent"),
/// so both normal stop AND restart after an engine crash restore the user's exact old volume (A3).
pub struct SpeakerMuteGuard {
    state_file: PathBuf,
}

impl SpeakerMuteGuard {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            state_file: data_dir.join(MUTE_RESTORE_FILE),
        }
    }

    /// Saves current speaker volume/mute state before muting the PC speakers.
    pub fn record_before_mute(&self, prev_volume: f64, prev_muted: bool) -> Result<(), String> {
        if let Some(p) = self.state_file.parent() {
            fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let raw = serde_json::to_vec(&SavedSpeakerState {
            volume: prev_volume.clamp(0.0, 1.0),
            muted: prev_muted,
        })
        .map_err(|e| e.to_string())?;
        fs::write(&self.state_file, raw).map_err(|e| e.to_string())
    }

    /// Restores and clears the saved volume if present (called on normal stop AND at engine boot
    /// to recover automatically after a crash!).
    pub fn take_pending_restore(&self) -> Option<(f64, bool)> {
        let raw = fs::read_to_string(&self.state_file).ok()?;
        let saved: SavedSpeakerState = serde_json::from_str(&raw).ok()?;
        let _ = fs::remove_file(&self.state_file);
        Some((saved.volume, saved.muted))
    }
}

//! Desktop audio loopback capture (48 kHz stereo) and crash-safe speaker mute restoration (A3).

#[cfg(any(test, target_os = "windows", target_os = "macos"))]
pub mod device;
#[cfg(target_os = "linux")]
pub mod linux;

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

static STATE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Where to remember that the speakers were silenced. Puts right what a crash left behind.
pub fn prepare(data_dir: &Path) {
    let _ = STATE.set(data_dir.to_path_buf());
    let guard = SpeakerMuteGuard::new(data_dir);
    // Sound tools can take a moment, and nothing waits for this.
    std::thread::spawn(move || {
        #[cfg(target_os = "linux")]
        linux::tidy();
        if let Some((_, muted)) = guard.take_pending_restore() {
            let _ = crate::apps::audio::set_muted(muted);
        }
    });
}

/// Keeps the speakers of this computer silent. Windows and macOS record what is played before
/// their mute takes it away.
#[cfg(any(target_os = "windows", target_os = "macos"))]
struct Muted;

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl Muted {
    fn start() -> Self {
        use crate::apps::audio;
        if let (Some(dir), Ok((volume, muted))) = (STATE.get(), audio::volume()) {
            let _ = SpeakerMuteGuard::new(dir).record_before_mute(f64::from(volume), muted);
        }
        let _ = audio::set_muted(true);
        Self
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl Drop for Muted {
    fn drop(&mut self) {
        let before = STATE
            .get()
            .and_then(|d| SpeakerMuteGuard::new(d).take_pending_restore());
        let _ = crate::apps::audio::set_muted(before.is_some_and(|b| b.1));
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
struct Quiet(device::DeviceLoopback, #[allow(dead_code)] Option<Muted>);

#[cfg(any(target_os = "windows", target_os = "macos"))]
impl Loopback for Quiet {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        self.0.read_stereo_48k(out)
    }

    fn ended(&self) -> bool {
        self.0.ended()
    }
}

/// Opens this computer's sound. With `quiet`, its own speakers stay silent meanwhile.
pub fn system_loopback(quiet: bool) -> Result<Box<dyn Loopback>, MediaError> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        let l = device::DeviceLoopback::open()?;
        Ok(Box::new(Quiet(l, quiet.then(Muted::start))))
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

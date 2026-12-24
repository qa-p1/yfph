//! Cross-platform virtual microphone output (`VMic` trait, `RecordingMic`, and OS backends) (M2/M6).

pub mod linux;
pub mod macos;
pub mod windows;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use thiserror::Error;

use crate::media::voice::DriftBuffer;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VMicError {
    #[error("virtual microphone setup is needed: {0}")]
    NeedsSetup(String),
    #[error("virtual microphone audio error: {0}")]
    Audio(String),
    #[error("virtual microphone not supported on this platform")]
    NotSupported,
}

/// Virtual microphone sink interface (`docs/architecture.md`).
pub trait VMic: Send {
    fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError>;
}

/// Opens the native virtual microphone output device for this operating system.
pub fn system_vmic() -> Result<Box<dyn VMic>, VMicError> {
    #[cfg(target_os = "windows")]
    {
        windows::WindowsVMic::open().map(|v| Box::new(v) as Box<dyn VMic>)
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacOsVMic::open().map(|v| Box::new(v) as Box<dyn VMic>)
    }
    #[cfg(target_os = "linux")]
    {
        linux::LinuxVMic::open().map(|v| Box::new(v) as Box<dyn VMic>)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err(VMicError::NotSupported)
    }
}

/// The app that listens to our microphone right now, when the system tells.
pub fn used_by() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        linux::used_by()
    }
    #[cfg(target_os = "windows")]
    {
        windows::used_by()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

/// Deterministic in-memory [`VMic`] recorder for engine tests.
#[derive(Debug, Default)]
pub struct RecordingMic {
    pub samples: Vec<f32>,
    pub peak: f32,
}

impl RecordingMic {
    pub fn new() -> Self {
        Self::default()
    }
}

impl VMic for RecordingMic {
    fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError> {
        for &s in mono_48k {
            self.peak = self.peak.max(s.abs());
        }
        self.samples.extend_from_slice(mono_48k);
        Ok(())
    }
}

/// Shared `cpal` output stream runner hosted on a dedicated thread so the handle is `Send` on all OSes.
#[allow(dead_code)]
pub(crate) struct CpalDeviceSink {
    drift: Arc<Mutex<DriftBuffer>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[allow(dead_code)]
impl CpalDeviceSink {
    pub fn open_matching(name_prefixes: &[&str], setup_hint: &str) -> Result<Self, VMicError> {
        let host = cpal::default_host();
        let device = host
            .output_devices()
            .map_err(|e| VMicError::Audio(e.to_string()))?
            .find(|d| {
                d.description().ok().is_some_and(|desc| {
                    let lower = desc.name().to_lowercase();
                    name_prefixes
                        .iter()
                        .any(|p| lower.contains(&p.to_lowercase()))
                })
            })
            .ok_or_else(|| VMicError::NeedsSetup(setup_hint.to_owned()))?;

        let drift = Arc::new(Mutex::new(DriftBuffer::new(20)));
        let stop = Arc::new(AtomicBool::new(false));
        let drift_bg = Arc::clone(&drift);
        let stop_bg = Arc::clone(&stop);

        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), VMicError>>();
        let thread = std::thread::spawn(move || {
            let cfg = cpal::StreamConfig {
                channels: 1,
                sample_rate: 48_000,
                buffer_size: cpal::BufferSize::Default,
            };
            let built = device.build_output_stream(
                cfg,
                move |data: &mut [f32], _| {
                    let mut buf = drift_bg.lock().unwrap_or_else(|e| e.into_inner());
                    buf.pull(data);
                },
                move |err| {
                    log::warn!("virtual mic cpal stream error: {err}");
                },
                None,
            );
            match built {
                Ok(stream) => {
                    if let Err(e) = stream.play() {
                        let _ = ready_tx.send(Err(VMicError::Audio(e.to_string())));
                        return;
                    }
                    let _ = ready_tx.send(Ok(()));
                    while !stop_bg.load(Ordering::Relaxed) {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    drop(stream);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(VMicError::Audio(e.to_string())));
                }
            }
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                drift,
                stop,
                thread: Some(thread),
            }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(VMicError::Audio(
                "audio thread exited unexpectedly".to_owned(),
            )),
        }
    }

    pub fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError> {
        let mut buf = self.drift.lock().unwrap_or_else(|e| e.into_inner());
        buf.push(mono_48k);
        Ok(())
    }
}

impl Drop for CpalDeviceSink {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

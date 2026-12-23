//! Cross-platform virtual camera output (`VCam` trait, `RecordingCam`, and OS backends) (M4).

pub mod linux;
pub mod macos;
pub mod windows;
pub mod windows10;

use thiserror::Error;

use crate::media::rtc::I420View;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VCamError {
    #[error("virtual camera setup is needed: {0}")]
    NeedsSetup(String),
    #[error("virtual camera frame size mismatch: expected {expected:?}, got {got:?}")]
    SizeMismatch {
        expected: (u32, u32),
        got: (u32, u32),
    },
    #[error("virtual camera write failed: {0}")]
    Io(String),
    #[error("virtual camera not supported on this platform")]
    NotSupported,
}

/// Virtual camera sink interface (`docs/architecture.md`).
pub trait VCam: Send {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError>;
    fn used_by(&self) -> Option<String>;
    fn size(&self) -> (u32, u32);
}

/// Opens the native virtual camera backend for this operating system at fixed `(width, height)` & `fps`.
pub fn system_vcam(size: (u32, u32), fps: u32) -> Result<Box<dyn VCam>, VCamError> {
    #[cfg(target_os = "windows")]
    {
        windows::WindowsVCam::open(size, fps).map(|v| Box::new(v) as Box<dyn VCam>)
    }
    #[cfg(target_os = "macos")]
    {
        macos::MacOsVCam::open(size, fps).map(|v| Box::new(v) as Box<dyn VCam>)
    }
    #[cfg(target_os = "linux")]
    {
        linux::LinuxVCam::open(size, fps).map(|v| Box::new(v) as Box<dyn VCam>)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (size, fps);
        Err(VCamError::NotSupported)
    }
}

/// Deterministic in-memory [`VCam`] recorder used by tests and dry-run proof tools.
#[derive(Debug)]
pub struct RecordingCam {
    size: (u32, u32),
    pub pushed_frames: u64,
    pub observed_sizes: Vec<(u32, u32)>,
    pub last_luma_checksum: u64,
    pub used_by_app: Option<String>,
}

impl RecordingCam {
    pub fn new(size: (u32, u32)) -> Self {
        Self {
            size,
            pushed_frames: 0,
            observed_sizes: Vec::new(),
            last_luma_checksum: 0,
            used_by_app: None,
        }
    }
}

impl VCam for RecordingCam {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError> {
        if (p.width, p.height) != self.size {
            return Err(VCamError::SizeMismatch {
                expected: self.size,
                got: (p.width, p.height),
            });
        }
        self.pushed_frames += 1;
        self.observed_sizes.push((p.width, p.height));
        self.last_luma_checksum = p.y.iter().fold(0u64, |acc, &b| acc.wrapping_add(b as u64));
        Ok(())
    }

    fn used_by(&self) -> Option<String> {
        self.used_by_app.clone()
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

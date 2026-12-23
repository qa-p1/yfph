//! Linux `v4l2loopback` virtual camera sink (`exclusive_caps=1 card_label="yfph Camera"`) (M1/M4).

#[cfg(target_os = "linux")]
use std::fs::{File, OpenOptions};
#[cfg(target_os = "linux")]
use std::io::Write;
#[cfg(target_os = "linux")]
use std::path::PathBuf;

use crate::media::rtc::I420View;
use crate::vcam::{VCam, VCamError};

/// Finds the `/dev/videoN` device path created by `v4l2loopback` with `"yfph"` in its card label.
#[cfg(target_os = "linux")]
pub fn find_yfph_video_device() -> Option<PathBuf> {
    let entries = std::fs::read_dir("/sys/devices/virtual/video4linux").ok()?;
    for entry in entries.flatten() {
        let name_path = entry.path().join("name");
        if let Ok(name) = std::fs::read_to_string(name_path) {
            if name.to_lowercase().contains("yfph") {
                if let Some(dev_name) = entry.file_name().to_str() {
                    return Some(PathBuf::from("/dev").join(dev_name));
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub struct LinuxVCam {
    size: (u32, u32),
    file: File,
    scratch: Vec<u8>,
}

#[cfg(target_os = "linux")]
impl LinuxVCam {
    pub fn open(size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        let dev_path = find_yfph_video_device().ok_or_else(|| {
            VCamError::NeedsSetup(
                "v4l2loopback device 'yfph Camera' not found. Run camera setup first.".to_owned(),
            )
        })?;
        let file = OpenOptions::new()
            .write(true)
            .open(&dev_path)
            .map_err(|e| VCamError::Io(format!("Could not open {}: {e}", dev_path.display())))?;

        let cap = (size.0 as usize) * (size.1 as usize) * 3 / 2;
        Ok(Self {
            size,
            file,
            scratch: Vec::with_capacity(cap),
        })
    }
}

#[cfg(target_os = "linux")]
impl VCam for LinuxVCam {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError> {
        if (p.width, p.height) != self.size {
            return Err(VCamError::SizeMismatch {
                expected: self.size,
                got: (p.width, p.height),
            });
        }
        let w = p.width as usize;
        let h = p.height as usize;
        let uv_w = w.div_ceil(2);
        let uv_h = h.div_ceil(2);
        self.scratch.clear();
        for row in 0..h {
            let start = row * p.y_stride;
            if let Some(slice) = p.y.get(start..start + w) {
                self.scratch.extend_from_slice(slice);
            }
        }
        for row in 0..uv_h {
            let start = row * p.u_stride;
            if let Some(slice) = p.u.get(start..start + uv_w) {
                self.scratch.extend_from_slice(slice);
            }
        }
        for row in 0..uv_h {
            let start = row * p.v_stride;
            if let Some(slice) = p.v.get(start..start + uv_w) {
                self.scratch.extend_from_slice(slice);
            }
        }
        self.file
            .write_all(&self.scratch)
            .map_err(|e| VCamError::Io(e.to_string()))
    }

    fn used_by(&self) -> Option<String> {
        None
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

#[cfg(not(target_os = "linux"))]
pub struct LinuxVCam;

#[cfg(not(target_os = "linux"))]
impl LinuxVCam {
    pub fn open(_size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        Err(VCamError::NotSupported)
    }
}

#[cfg(not(target_os = "linux"))]
impl VCam for LinuxVCam {
    fn push(&mut self, _p: &I420View<'_>) -> Result<(), VCamError> {
        Err(VCamError::NotSupported)
    }
    fn used_by(&self) -> Option<String> {
        None
    }
    fn size(&self) -> (u32, u32) {
        (0, 0)
    }
}

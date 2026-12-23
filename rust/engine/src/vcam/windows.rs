//! Windows 11 Media Foundation virtual camera pipe client (`\\.\pipe\yfph-cam`) (M1/M4).
//!
//! Pairs with the MIT COM server in `native/windows/vcam/vcam.cpp`.

#[cfg(target_os = "windows")]
use std::fs::{File, OpenOptions};
#[cfg(target_os = "windows")]
use std::io::Write;

use crate::media::rtc::I420View;
use crate::vcam::{VCam, VCamError};

pub const PIPE_FRAME_MAGIC: u32 = 0x4850_4659; // 'YFPH'
pub const PIPE_PATH: &str = r"\\.\pipe\yfph-cam";

#[cfg(target_os = "windows")]
pub struct WindowsVCam {
    size: (u32, u32),
    pipe: File,
    packet: Vec<u8>,
}

#[cfg(target_os = "windows")]
impl WindowsVCam {
    pub fn open(size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        let pipe = OpenOptions::new()
            .write(true)
            .open(PIPE_PATH)
            .map_err(|_| {
                VCamError::NeedsSetup(
                "yfph Camera COM driver is not registered or active. Click Set up camera first."
                    .to_owned(),
            )
            })?;
        let cap = 20 + (size.0 as usize) * (size.1 as usize) * 3 / 2;
        Ok(Self {
            size,
            pipe,
            packet: Vec::with_capacity(cap),
        })
    }
}

#[cfg(target_os = "windows")]
impl VCam for WindowsVCam {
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
        let payload_len = (w * h + uv_w * uv_h * 2) as u32;

        self.packet.clear();
        self.packet
            .extend_from_slice(&PIPE_FRAME_MAGIC.to_le_bytes());
        self.packet.extend_from_slice(&p.width.to_le_bytes());
        self.packet.extend_from_slice(&p.height.to_le_bytes());
        self.packet.extend_from_slice(&1u32.to_le_bytes()); // format = 1 (I420)
        self.packet.extend_from_slice(&payload_len.to_le_bytes());

        for row in 0..h {
            let start = row * p.y_stride;
            if let Some(slice) = p.y.get(start..start + w) {
                self.packet.extend_from_slice(slice);
            }
        }
        for row in 0..uv_h {
            let start = row * p.u_stride;
            if let Some(slice) = p.u.get(start..start + uv_w) {
                self.packet.extend_from_slice(slice);
            }
        }
        for row in 0..uv_h {
            let start = row * p.v_stride;
            if let Some(slice) = p.v.get(start..start + uv_w) {
                self.packet.extend_from_slice(slice);
            }
        }
        self.pipe
            .write_all(&self.packet)
            .map_err(|e| VCamError::Io(e.to_string()))
    }

    fn used_by(&self) -> Option<String> {
        None
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

#[cfg(not(target_os = "windows"))]
pub struct WindowsVCam;

#[cfg(not(target_os = "windows"))]
impl WindowsVCam {
    pub fn open(_size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        Err(VCamError::NotSupported)
    }
}

#[cfg(not(target_os = "windows"))]
impl VCam for WindowsVCam {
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

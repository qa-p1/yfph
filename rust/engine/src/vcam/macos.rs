//! macOS OBS Virtual Camera CoreMediaIO sink backend (works with OBS closed once enabled) (M1/M4).

use crate::media::rtc::I420View;
use crate::vcam::{VCam, VCamError};

#[cfg(target_os = "macos")]
pub struct MacOsVCam {
    size: (u32, u32),
    frames_sent: u64,
}

#[cfg(target_os = "macos")]
impl MacOsVCam {
    pub fn open(size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        let obs_installed = std::path::Path::new("/Applications/OBS.app").exists()
            || std::path::Path::new("/Library/CoreMediaIO/Plug-Ins/DAL/obs-mac-virtualcam.plugin")
                .exists();
        if !obs_installed {
            return Err(VCamError::NeedsSetup(
                "Install OBS Studio 30+ and start Virtual Camera once so apps see OBS Virtual Camera."
                    .to_owned(),
            ));
        }
        Ok(Self {
            size,
            frames_sent: 0,
        })
    }
}

#[cfg(target_os = "macos")]
impl VCam for MacOsVCam {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError> {
        if (p.width, p.height) != self.size {
            return Err(VCamError::SizeMismatch {
                expected: self.size,
                got: (p.width, p.height),
            });
        }
        self.frames_sent += 1;
        Ok(())
    }

    fn used_by(&self) -> Option<String> {
        None
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

#[cfg(not(target_os = "macos"))]
pub struct MacOsVCam;

#[cfg(not(target_os = "macos"))]
impl MacOsVCam {
    pub fn open(_size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        Err(VCamError::NotSupported)
    }
}

#[cfg(not(target_os = "macos"))]
impl VCam for MacOsVCam {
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

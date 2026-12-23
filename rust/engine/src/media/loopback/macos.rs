//! macOS ScreenCaptureKit desktop audio loopback capture backend (A3).

use crate::media::loopback::Loopback;
use crate::media::MediaError;

pub struct MacOsLoopback;

impl MacOsLoopback {
    pub fn open(_quiet: bool) -> Result<Self, MediaError> {
        #[cfg(target_os = "macos")]
        {
            Ok(Self)
        }
        #[cfg(not(target_os = "macos"))]
        {
            Err(MediaError::NotSupported(
                "macOS ScreenCaptureKit audio loopback only".to_owned(),
            ))
        }
    }
}

impl Loopback for MacOsLoopback {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        out.fill(0.0);
        out.len()
    }
}

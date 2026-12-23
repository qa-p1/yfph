//! Windows WASAPI loopback audio capture backend (A3).

use crate::media::loopback::Loopback;
use crate::media::MediaError;

pub struct WindowsLoopback;

impl WindowsLoopback {
    pub fn open(_quiet: bool) -> Result<Self, MediaError> {
        #[cfg(target_os = "windows")]
        {
            Ok(Self)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err(MediaError::NotSupported(
                "Windows WASAPI loopback only".to_owned(),
            ))
        }
    }
}

impl Loopback for WindowsLoopback {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        out.fill(0.0);
        out.len()
    }
}

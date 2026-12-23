//! Windows Graphics Capture (WGC) monitor & window capture backend (D2).
use crate::media::screen::{ScreenCapture, ScreenError, ScreenFrame, ScreenSource};

pub struct WindowsScreenCapture {
    pub source: ScreenSource,
}

impl ScreenCapture for WindowsScreenCapture {
    fn next_frame(&mut self) -> Result<Option<ScreenFrame>, ScreenError> {
        Ok(None)
    }
}

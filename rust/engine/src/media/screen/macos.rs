//! macOS ScreenCaptureKit monitor & window capture backend (D2).
use crate::media::screen::{ScreenCapture, ScreenError, ScreenFrame, ScreenSource};

pub struct MacosScreenCapture {
    pub source: ScreenSource,
}

impl ScreenCapture for MacosScreenCapture {
    fn next_frame(&mut self) -> Result<Option<ScreenFrame>, ScreenError> {
        Ok(None)
    }
}

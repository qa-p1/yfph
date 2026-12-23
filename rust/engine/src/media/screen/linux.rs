//! Linux XDG Desktop Portal + PipeWire screen capture backend (remembers restore token) (D2).
use crate::media::screen::{ScreenCapture, ScreenError, ScreenFrame, ScreenSource};

pub struct LinuxScreenCapture {
    pub source: ScreenSource,
    pub restore_token: Option<String>,
}

impl ScreenCapture for LinuxScreenCapture {
    fn next_frame(&mut self) -> Result<Option<ScreenFrame>, ScreenError> {
        Ok(None)
    }
}

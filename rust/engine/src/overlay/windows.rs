//! Windows layered click-through topmost overlay (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST`).

use crate::overlay::{OverlayBackend, OverlayState};

#[derive(Default)]
pub struct WindowsOverlayBackend {
    pub last: OverlayState,
}

impl OverlayBackend for WindowsOverlayBackend {
    fn supported(&self) -> bool {
        cfg!(target_os = "windows")
    }

    fn apply(&mut self, state: &OverlayState) {
        self.last = state.clone();
    }
}

//! macOS non-activating click-through NSWindow overlay (`ignoresMouseEvents = true`).

use crate::overlay::{OverlayBackend, OverlayState};

#[derive(Default)]
pub struct MacosOverlayBackend {
    pub last: OverlayState,
}

impl OverlayBackend for MacosOverlayBackend {
    fn supported(&self) -> bool {
        cfg!(target_os = "macos")
    }

    fn apply(&mut self, state: &OverlayState) {
        self.last = state.clone();
    }
}

//! Linux click-through overlay capability check (X11 shape / Wayland layer-shell).

use crate::overlay::{OverlayBackend, OverlayState};

/// Returns true on Linux desktops that support transparent click-through overlays
/// (X11 compositors or wlroots/layer-shell compositors). Pure GNOME Wayland without
/// layer-shell returns false so Slides hides Laser/Spotlight/Ink tabs cleanly.
pub fn desktop_supports_overlay(session_type: &str, desktop: &str) -> bool {
    if session_type.eq_ignore_ascii_case("x11") {
        return true;
    }
    let d = desktop.to_ascii_lowercase();
    d.contains("hyprland") || d.contains("sway") || d.contains("kde") || d.contains("wlroots")
}

pub struct LinuxOverlayBackend {
    supported: bool,
    pub last: OverlayState,
}

impl Default for LinuxOverlayBackend {
    fn default() -> Self {
        let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Self {
            supported: desktop_supports_overlay(&session, &desktop),
            last: OverlayState::default(),
        }
    }
}

impl OverlayBackend for LinuxOverlayBackend {
    fn supported(&self) -> bool {
        self.supported
    }

    fn apply(&mut self, state: &OverlayState) {
        self.last = state.clone();
    }
}

//! Linux virtual monitor support (Hyprland, Sway, GNOME/KDE Portal virtual output; X11 mirror-only) (D1).

use std::collections::HashMap;

use crate::vscreen::{ScreenId, ScreenSpec, VScreenError, VScreens};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxVScreenBackend {
    Hyprland,
    Sway,
    PortalVirtual,
    MirrorOnly,
}

/// Detects the Linux virtual display method from environment variables.
pub fn detect_linux_backend(session_type: &str, desktop: &str) -> LinuxVScreenBackend {
    if session_type.eq_ignore_ascii_case("x11") {
        return LinuxVScreenBackend::MirrorOnly;
    }
    let d = desktop.to_ascii_lowercase();
    if d.contains("hyprland") {
        LinuxVScreenBackend::Hyprland
    } else if d.contains("sway") {
        LinuxVScreenBackend::Sway
    } else if d.contains("gnome") || d.contains("kde") || d.contains("plasma") {
        LinuxVScreenBackend::PortalVirtual
    } else {
        LinuxVScreenBackend::MirrorOnly
    }
}

pub struct LinuxVScreens {
    backend: LinuxVScreenBackend,
    screens: HashMap<ScreenId, ScreenSpec>,
    next_id: u32,
}

impl Default for LinuxVScreens {
    fn default() -> Self {
        let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Self {
            backend: detect_linux_backend(&session, &desktop),
            screens: HashMap::new(),
            next_id: 0,
        }
    }
}

impl LinuxVScreens {
    pub fn backend(&self) -> LinuxVScreenBackend {
        self.backend
    }
}

impl VScreens for LinuxVScreens {
    fn add(&mut self, s: ScreenSpec) -> Result<ScreenId, VScreenError> {
        if self.backend == LinuxVScreenBackend::MirrorOnly {
            return Err(VScreenError::NotSupported);
        }
        self.next_id += 1;
        let id = ScreenId(format!("HEADLESS-yfph-{}", self.next_id));
        match self.backend {
            LinuxVScreenBackend::Hyprland => {
                let _ = std::process::Command::new("hyprctl")
                    .args(["output", "create", "headless", &id.0])
                    .spawn();
            }
            LinuxVScreenBackend::Sway => {
                let _ = std::process::Command::new("swaymsg")
                    .args(["create_output"])
                    .spawn();
            }
            LinuxVScreenBackend::PortalVirtual => {}
            LinuxVScreenBackend::MirrorOnly => return Err(VScreenError::NotSupported),
        }
        self.screens.insert(id.clone(), s);
        Ok(id)
    }

    fn change(&mut self, id: &ScreenId, s: ScreenSpec) -> Result<(), VScreenError> {
        if !self.screens.contains_key(id) {
            return Err(VScreenError::NotFound(id.0.clone()));
        }
        self.screens.insert(id.clone(), s);
        Ok(())
    }

    fn remove(&mut self, id: &ScreenId) -> Result<(), VScreenError> {
        if self.backend == LinuxVScreenBackend::Hyprland {
            let _ = std::process::Command::new("hyprctl")
                .args(["output", "remove", &id.0])
                .spawn();
        }
        self.screens.remove(id);
        Ok(())
    }

    fn list(&self) -> Vec<(ScreenId, ScreenSpec)> {
        self.screens
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

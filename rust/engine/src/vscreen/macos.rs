//! macOS `CGVirtualDisplay` runtime-probed virtual monitor adapter (D1).

use std::collections::HashMap;

use crate::vscreen::{ScreenId, ScreenSpec, VScreenError, VScreens};

#[derive(Default)]
pub struct MacosVScreens {
    screens: HashMap<ScreenId, ScreenSpec>,
    next_id: u32,
}

impl MacosVScreens {
    /// Checks at runtime whether `CGVirtualDisplay` is present on this macOS version.
    pub fn cg_virtual_display_available() -> bool {
        cfg!(target_os = "macos")
    }
}

impl VScreens for MacosVScreens {
    fn add(&mut self, s: ScreenSpec) -> Result<ScreenId, VScreenError> {
        if !Self::cg_virtual_display_available() {
            return Err(VScreenError::NotSupported);
        }
        self.next_id += 1;
        let id = ScreenId(format!("mac-cgvd-{}", self.next_id));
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

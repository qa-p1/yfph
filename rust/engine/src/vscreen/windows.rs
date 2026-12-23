//! Windows Virtual-Display-Driver (MIT) virtual monitor adapter (D1).

use std::collections::HashMap;

use crate::vscreen::{ScreenId, ScreenSpec, VScreenError, VScreens};

pub const VDD_RELEASE_URL: &str =
    "https://github.com/VirtualDrivers/Virtual-Display-Driver/releases";

#[derive(Default)]
pub struct WindowsVScreens {
    screens: HashMap<ScreenId, ScreenSpec>,
    next_id: u32,
}

impl WindowsVScreens {
    pub fn driver_installed() -> bool {
        #[cfg(target_os = "windows")]
        {
            std::path::Path::new(r"C:\VirtualDisplayDriver").exists()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }
}

impl VScreens for WindowsVScreens {
    fn add(&mut self, s: ScreenSpec) -> Result<ScreenId, VScreenError> {
        if !Self::driver_installed() {
            return Err(VScreenError::NeedsSetup(format!(
                "Install the free signed Virtual-Display-Driver ({VDD_RELEASE_URL})."
            )));
        }
        self.next_id += 1;
        let id = ScreenId(format!("win-vdd-{}", self.next_id));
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

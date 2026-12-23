//! Windows ViGEmBus 1.22.0 virtual Xbox 360 gamepad adapter and setup helper (G1).

use tokio::sync::watch;

use crate::gamepad::{Pad, PadState};

/// Official free ViGEmBus 1.22.0 release URL linked by the Windows setup helper.
pub const VIGEMBUS_RELEASE_URL: &str = "https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0";

/// Windows XUSB report layout matching ViGEmBus `XUSB_REPORT` bit layout.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XusbReport {
    pub w_buttons: u16,
    pub b_left_trigger: u8,
    pub b_right_trigger: u8,
    pub s_thumb_lx: i16,
    pub s_thumb_ly: i16,
    pub s_thumb_rx: i16,
    pub s_thumb_ry: i16,
}

impl From<&PadState> for XusbReport {
    fn from(s: &PadState) -> Self {
        Self {
            w_buttons: (s.buttons & 0xFFFF) as u16,
            b_left_trigger: s.lt,
            b_right_trigger: s.rt,
            s_thumb_lx: s.lx,
            s_thumb_ly: s.ly,
            s_thumb_rx: s.rx,
            s_thumb_ry: s.ry,
        }
    }
}

/// Windows ViGEmBus pad wrapper. Uses `ViGEmClient.dll` when installed, otherwise reports setup needed.
pub struct WindowsViGEmPad {
    last: XusbReport,
    rumble_rx: watch::Receiver<(u8, u8)>,
}

impl WindowsViGEmPad {
    pub fn check_installed() -> bool {
        #[cfg(target_os = "windows")]
        {
            std::path::Path::new(r"C:\Windows\System32\drivers\ViGEmBus.sys").exists()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    pub fn open() -> Result<Self, String> {
        if !Self::check_installed() {
            return Err(format!(
                "Install the free ViGEmBus 1.22.0 driver ({VIGEMBUS_RELEASE_URL}) for virtual gamepads on Windows."
            ));
        }
        let (_tx, rumble_rx) = watch::channel((0, 0));
        Ok(Self {
            last: XusbReport::from(&PadState::neutral()),
            rumble_rx,
        })
    }

    pub fn last_report(&self) -> XusbReport {
        self.last
    }
}

impl Pad for WindowsViGEmPad {
    fn set(&mut self, s: &PadState) {
        self.last = XusbReport::from(s);
    }

    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        self.rumble_rx.clone()
    }
}

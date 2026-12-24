//! A virtual Xbox 360 controller on Windows, through the free ViGEmBus driver.

use crate::gamepad::PadState;

/// Where the driver comes from.
pub const VIGEMBUS_RELEASE_URL: &str = "https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0";

/// What an Xbox 360 controller tells Windows.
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

#[cfg(target_os = "windows")]
pub use real::{installed, WindowsPad};

#[cfg(target_os = "windows")]
mod real {
    use tokio::sync::watch;
    use vigem_client::{Client, Error, TargetId, XButtons, XGamepad, Xbox360Wired};

    use super::XusbReport;
    use crate::gamepad::{Pad, PadState};

    /// Whether the driver answers. A file on the disk alone does not say that it runs.
    pub fn installed() -> bool {
        Client::connect().is_ok()
    }

    /// Plugged in while it exists; dropping it pulls it out.
    pub struct WindowsPad {
        target: Xbox360Wired<Client>,
        rumble: watch::Receiver<(u8, u8)>,
    }

    impl WindowsPad {
        pub fn open() -> Result<Self, String> {
            let say = |e: Error| match e {
                Error::BusNotFound => {
                    "Windows needs the free ViGEmBus driver for controllers.".to_owned()
                }
                Error::NoFreeSlot => "Too many controllers are plugged in already.".to_owned(),
                e => format!("The controller could not be plugged in: {e}"),
            };
            let client = Client::connect().map_err(say)?;
            let mut target = Xbox360Wired::new(client, TargetId::XBOX360_WIRED);
            target.plugin().map_err(say)?;
            target.wait_ready().map_err(say)?;
            let (tx, rumble) = watch::channel((0, 0));
            // The thread ends by itself when the controller is pulled out.
            match target.request_notification() {
                Ok(n) => {
                    n.spawn_thread(move |_, v| {
                        let _ = tx.send((v.small_motor, v.large_motor));
                    });
                }
                Err(e) => log::warn!("gamepad: no rumble: {e}"),
            }
            Ok(Self { target, rumble })
        }
    }

    impl Pad for WindowsPad {
        fn set(&mut self, s: &PadState) {
            let r = XusbReport::from(s);
            let _ = self.target.update(&XGamepad {
                buttons: XButtons { raw: r.w_buttons },
                left_trigger: r.b_left_trigger,
                right_trigger: r.b_right_trigger,
                thumb_lx: r.s_thumb_lx,
                thumb_ly: r.s_thumb_ly,
                thumb_rx: r.s_thumb_rx,
                thumb_ry: r.s_thumb_ry,
            });
        }

        fn rumble(&self) -> watch::Receiver<(u8, u8)> {
            self.rumble.clone()
        }
    }
}

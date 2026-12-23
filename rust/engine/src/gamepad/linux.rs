//! Linux `uinput` virtual Xbox 360 gamepad adapter (G1).

use tokio::sync::watch;

use crate::gamepad::{Pad, PadState};

/// Virtual Xbox 360 gamepad backed by Linux `/dev/uinput` when accessible.
pub struct LinuxUinputPad {
    last: PadState,
    rumble_rx: watch::Receiver<(u8, u8)>,
    #[cfg(target_os = "linux")]
    _device: Option<evdev::uinput::VirtualDevice>,
}

impl LinuxUinputPad {
    /// Creates a Linux virtual gamepad, falling back cleanly when `/dev/uinput` isn't accessible.
    pub fn open() -> Result<Self, String> {
        let (_tx, rumble_rx) = watch::channel((0, 0));
        #[cfg(target_os = "linux")]
        {
            use evdev::{
                uinput::VirtualDevice, AbsInfo, AbsoluteAxisCode, AttributeSet, KeyCode,
                UinputAbsSetup,
            };
            let mut keys = AttributeSet::<KeyCode>::new();
            for k in [
                KeyCode::BTN_SOUTH,
                KeyCode::BTN_EAST,
                KeyCode::BTN_NORTH,
                KeyCode::BTN_WEST,
                KeyCode::BTN_TL,
                KeyCode::BTN_TR,
                KeyCode::BTN_SELECT,
                KeyCode::BTN_START,
                KeyCode::BTN_MODE,
                KeyCode::BTN_THUMBL,
                KeyCode::BTN_THUMBR,
            ] {
                keys.insert(k);
            }
            let stick = AbsInfo::new(0, -32768, 32767, 16, 128, 0);
            let trig = AbsInfo::new(0, 0, 255, 0, 0, 0);
            let hat = AbsInfo::new(0, -1, 1, 0, 0, 0);
            let dev = VirtualDevice::builder()
                .map_err(|e| format!("uinput unavailable: {e}"))?
                .name("yfph Gamepad")
                .with_keys(&keys)
                .map_err(|e| format!("uinput keys failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_X, stick))
                .map_err(|e| format!("uinput ABS_X failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Y, stick))
                .map_err(|e| format!("uinput ABS_Y failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RX, stick))
                .map_err(|e| format!("uinput ABS_RX failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RY, stick))
                .map_err(|e| format!("uinput ABS_RY failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_Z, trig))
                .map_err(|e| format!("uinput ABS_Z failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_RZ, trig))
                .map_err(|e| format!("uinput ABS_RZ failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0X, hat))
                .map_err(|e| format!("uinput ABS_HAT0X failed: {e}"))?
                .with_absolute_axis(&UinputAbsSetup::new(AbsoluteAxisCode::ABS_HAT0Y, hat))
                .map_err(|e| format!("uinput ABS_HAT0Y failed: {e}"))?
                .build()
                .map_err(|e| format!("uinput build failed: {e}"))?;
            Ok(Self {
                last: PadState::neutral(),
                rumble_rx,
                _device: Some(dev),
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err("Linux uinput gamepad is only available on Linux".to_string())
        }
    }
}

impl Pad for LinuxUinputPad {
    fn set(&mut self, s: &PadState) {
        self.last = *s;
        #[cfg(target_os = "linux")]
        if let Some(dev) = self._device.as_mut() {
            use crate::gamepad::buttons;
            use evdev::{AbsoluteAxisCode, EventType, InputEvent, KeyCode};
            let hat_x = i32::from((s.buttons & buttons::DPAD_RIGHT) != 0)
                - i32::from((s.buttons & buttons::DPAD_LEFT) != 0);
            let hat_y = i32::from((s.buttons & buttons::DPAD_DOWN) != 0)
                - i32::from((s.buttons & buttons::DPAD_UP) != 0);
            let events = [
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_SOUTH.code(),
                    i32::from((s.buttons & buttons::A) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_EAST.code(),
                    i32::from((s.buttons & buttons::B) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_WEST.code(),
                    i32::from((s.buttons & buttons::X) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_NORTH.code(),
                    i32::from((s.buttons & buttons::Y) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_TL.code(),
                    i32::from((s.buttons & buttons::LB) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_TR.code(),
                    i32::from((s.buttons & buttons::RB) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_SELECT.code(),
                    i32::from((s.buttons & buttons::BACK) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_START.code(),
                    i32::from((s.buttons & buttons::START) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_MODE.code(),
                    i32::from((s.buttons & buttons::GUIDE) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_THUMBL.code(),
                    i32::from((s.buttons & buttons::LTHUMB) != 0),
                ),
                InputEvent::new(
                    EventType::KEY.0,
                    KeyCode::BTN_THUMBR.code(),
                    i32::from((s.buttons & buttons::RTHUMB) != 0),
                ),
                InputEvent::new(
                    EventType::ABSOLUTE.0,
                    AbsoluteAxisCode::ABS_X.0,
                    i32::from(s.lx),
                ),
                InputEvent::new(
                    EventType::ABSOLUTE.0,
                    AbsoluteAxisCode::ABS_Y.0,
                    -i32::from(s.ly),
                ),
                InputEvent::new(
                    EventType::ABSOLUTE.0,
                    AbsoluteAxisCode::ABS_RX.0,
                    i32::from(s.rx),
                ),
                InputEvent::new(
                    EventType::ABSOLUTE.0,
                    AbsoluteAxisCode::ABS_RY.0,
                    -i32::from(s.ry),
                ),
                InputEvent::new(
                    EventType::ABSOLUTE.0,
                    AbsoluteAxisCode::ABS_Z.0,
                    i32::from(s.lt),
                ),
                InputEvent::new(
                    EventType::ABSOLUTE.0,
                    AbsoluteAxisCode::ABS_RZ.0,
                    i32::from(s.rt),
                ),
                InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0X.0, hat_x),
                InputEvent::new(EventType::ABSOLUTE.0, AbsoluteAxisCode::ABS_HAT0Y.0, hat_y),
            ];
            let _ = dev.emit(&events);
        }
    }

    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        self.rumble_rx.clone()
    }
}

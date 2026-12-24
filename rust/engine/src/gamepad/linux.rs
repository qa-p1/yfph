//! A virtual Xbox 360 controller on Linux, through `/dev/uinput`.
//!
//! It has the same numbers and axes as the real one, so games know its buttons at once.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode as Axis, AttributeSet, BusType, EventSummary, EventType,
    FFEffectCode, FFEffectKind, FFStatusCode, InputEvent, InputId, KeyCode, UInputCode,
    UinputAbsSetup,
};
use tokio::sync::watch;

use crate::gamepad::{buttons, Pad, PadState};

const KEYS: [(u32, KeyCode); 11] = [
    (buttons::A, KeyCode::BTN_SOUTH),
    (buttons::B, KeyCode::BTN_EAST),
    // The names of X and Y are swapped in the kernel's driver for Xbox controllers.
    (buttons::X, KeyCode::BTN_NORTH),
    (buttons::Y, KeyCode::BTN_WEST),
    (buttons::LB, KeyCode::BTN_TL),
    (buttons::RB, KeyCode::BTN_TR),
    (buttons::BACK, KeyCode::BTN_SELECT),
    (buttons::START, KeyCode::BTN_START),
    (buttons::GUIDE, KeyCode::BTN_MODE),
    (buttons::LTHUMB, KeyCode::BTN_THUMBL),
    (buttons::RTHUMB, KeyCode::BTN_THUMBR),
];

fn events(s: &PadState) -> Vec<InputEvent> {
    let down = |b: u32| i32::from(s.buttons & b != 0);
    // Up is negative for the kernel. `-32768` has no positive partner in 16 bits.
    let up = |v: i16| -i32::from(v.max(-32767));
    let axis = |a: Axis, v: i32| InputEvent::new(EventType::ABSOLUTE.0, a.0, v);
    let mut out: Vec<InputEvent> = KEYS
        .iter()
        .map(|(b, k)| InputEvent::new(EventType::KEY.0, k.code(), down(*b)))
        .collect();
    out.extend([
        axis(Axis::ABS_X, i32::from(s.lx)),
        axis(Axis::ABS_Y, up(s.ly)),
        axis(Axis::ABS_RX, i32::from(s.rx)),
        axis(Axis::ABS_RY, up(s.ry)),
        axis(Axis::ABS_Z, i32::from(s.lt)),
        axis(Axis::ABS_RZ, i32::from(s.rt)),
        axis(
            Axis::ABS_HAT0X,
            down(buttons::DPAD_RIGHT) - down(buttons::DPAD_LEFT),
        ),
        axis(
            Axis::ABS_HAT0Y,
            down(buttons::DPAD_DOWN) - down(buttons::DPAD_UP),
        ),
    ]);
    out
}

fn build() -> std::io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for (_, k) in KEYS {
        keys.insert(k);
    }
    let mut ff = AttributeSet::<FFEffectCode>::new();
    ff.insert(FFEffectCode::FF_RUMBLE);
    let mut b = VirtualDevice::builder()?
        .name("Microsoft X-Box 360 pad")
        .input_id(InputId::new(BusType::BUS_USB, 0x045e, 0x028e, 0x0110))
        .with_keys(&keys)?;
    let stick = AbsInfo::new(0, -32768, 32767, 16, 128, 0);
    let trigger = AbsInfo::new(0, 0, 255, 0, 0, 0);
    let hat = AbsInfo::new(0, -1, 1, 0, 0, 0);
    for (axis, info) in [
        (Axis::ABS_X, stick),
        (Axis::ABS_Y, stick),
        (Axis::ABS_RX, stick),
        (Axis::ABS_RY, stick),
        (Axis::ABS_Z, trigger),
        (Axis::ABS_RZ, trigger),
        (Axis::ABS_HAT0X, hat),
        (Axis::ABS_HAT0Y, hat),
    ] {
        b = b.with_absolute_axis(&UinputAbsSetup::new(axis, info))?;
    }
    b.with_ff(&ff)?.with_ff_effects_max(16).build()
}

/// The effects a game has stored, and which of them run until when.
#[derive(Default)]
struct Rumble {
    effects: HashMap<i16, ((u8, u8), u16)>,
    running: HashMap<i16, Option<Instant>>,
}

impl Rumble {
    fn play(&mut self, id: i16, times: i32, now: Instant) {
        if times <= 0 {
            self.running.remove(&id);
        } else if let Some((_, long)) = self.effects.get(&id) {
            // Zero means until the game stops it.
            let until = (*long > 0).then(|| {
                now + Duration::from_millis(u64::from(*long)) * times.unsigned_abs().min(1000)
            });
            self.running.insert(id, until);
        }
    }

    fn now(&mut self, now: Instant) -> (u8, u8) {
        self.running.retain(|_, t| t.is_none_or(|t| t > now));
        self.running
            .keys()
            .filter_map(|id| Some(self.effects.get(id)?.0))
            .fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1)))
    }

    fn handle(&mut self, dev: &mut VirtualDevice, all: Vec<InputEvent>) {
        for e in all {
            match e.destructure() {
                EventSummary::UInput(ev, UInputCode::UI_FF_UPLOAD, _) => {
                    // A game waits for the answer to this, so it always gets one.
                    if let Ok(up) = dev.process_ff_upload(ev) {
                        let data = up.effect();
                        if let FFEffectKind::Rumble {
                            strong_magnitude,
                            weak_magnitude,
                        } = data.kind
                        {
                            let motors =
                                ((weak_magnitude >> 8) as u8, (strong_magnitude >> 8) as u8);
                            self.effects
                                .insert(up.effect_id(), (motors, data.replay.length));
                        }
                    }
                }
                EventSummary::UInput(ev, UInputCode::UI_FF_ERASE, _) => {
                    if let Ok(gone) = dev.process_ff_erase(ev) {
                        let id = gone.effect_id() as i16;
                        self.effects.remove(&id);
                        self.running.remove(&id);
                    }
                }
                EventSummary::ForceFeedback(_, code, times) => {
                    self.play(code.0 as i16, times, Instant::now());
                }
                EventSummary::ForceFeedbackStatus(_, FFStatusCode(_), _) => {}
                _ => {}
            }
        }
    }
}

/// Plugged in while it exists.
pub struct LinuxPad {
    dev: Arc<Mutex<VirtualDevice>>,
    rumble: watch::Receiver<(u8, u8)>,
    stop: Arc<AtomicBool>,
}

impl LinuxPad {
    pub fn open() -> Result<Self, String> {
        let dev = build().map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::NotFound => {
                "Linux does not let yfph plug in a controller yet.".to_owned()
            }
            _ => format!("The controller could not be plugged in: {e}"),
        })?;
        // The device is shared with the thread for rumble, so reading must never wait.
        let fd = std::os::fd::AsRawFd::as_raw_fd(&dev);
        // SAFETY: the descriptor belongs to `dev`, which is alive here.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
        let dev = Arc::new(Mutex::new(dev));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rumble) = watch::channel((0, 0));
        let (d, s) = (Arc::clone(&dev), Arc::clone(&stop));
        std::thread::spawn(move || {
            let mut r = Rumble::default();
            while !s.load(Ordering::Relaxed) {
                {
                    let mut d = d.lock().unwrap_or_else(|e| e.into_inner());
                    let all = d.fetch_events().map(Iterator::collect).unwrap_or_default();
                    r.handle(&mut d, all);
                }
                let v = r.now(Instant::now());
                tx.send_if_modified(|old| std::mem::replace(old, v) != v);
                std::thread::sleep(Duration::from_millis(8));
            }
        });
        Ok(Self { dev, rumble, stop })
    }
}

impl Drop for LinuxPad {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Pad for LinuxPad {
    fn set(&mut self, s: &PadState) {
        let mut d = self.dev.lock().unwrap_or_else(|e| e.into_inner());
        let _ = d.emit(&events(s));
    }

    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        self.rumble.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sticks_and_buttons_go_where_games_expect_them() {
        let s = PadState {
            buttons: buttons::A | buttons::DPAD_UP,
            ly: i16::MIN,
            rt: 200,
            ..PadState::neutral()
        };
        let all = events(&s);
        let of = |t: EventType, c: u16| {
            all.iter()
                .find(|e| e.event_type() == t && e.code() == c)
                .map(|e| e.value())
        };
        assert_eq!(of(EventType::KEY, KeyCode::BTN_SOUTH.code()), Some(1));
        assert_eq!(of(EventType::KEY, KeyCode::BTN_EAST.code()), Some(0));
        assert_eq!(of(EventType::ABSOLUTE, Axis::ABS_Y.0), Some(32767));
        assert_eq!(of(EventType::ABSOLUTE, Axis::ABS_HAT0Y.0), Some(-1));
        assert_eq!(of(EventType::ABSOLUTE, Axis::ABS_RZ.0), Some(200));
    }

    #[test]
    fn rumble_ends_when_its_time_is_over() {
        let mut r = Rumble::default();
        let t = Instant::now();
        r.effects.insert(1, ((10, 200), 100));
        r.effects.insert(2, ((90, 20), 0));
        r.play(1, 1, t);
        r.play(2, 1, t);
        assert_eq!(r.now(t), (90, 200));
        assert_eq!(r.now(t + Duration::from_millis(150)), (90, 20));
        r.play(2, 0, t);
        assert_eq!(r.now(t), (0, 0));
    }
}

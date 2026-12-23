//! Virtual gamepad support (G1): Windows ViGEmBus, Linux `uinput`, and macOS/universal keymap fallback.

pub mod keys;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod windows;

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

/// Standard Xbox 360 / XInput button bitmask constants.
pub mod buttons {
    pub const DPAD_UP: u32 = 0x0001;
    pub const DPAD_DOWN: u32 = 0x0002;
    pub const DPAD_LEFT: u32 = 0x0004;
    pub const DPAD_RIGHT: u32 = 0x0008;
    pub const START: u32 = 0x0010;
    pub const BACK: u32 = 0x0020;
    pub const LTHUMB: u32 = 0x0040;
    pub const RTHUMB: u32 = 0x0080;
    pub const LB: u32 = 0x0100;
    pub const RB: u32 = 0x0200;
    pub const GUIDE: u32 = 0x0400;
    pub const A: u32 = 0x1000;
    pub const B: u32 = 0x2000;
    pub const X: u32 = 0x4000;
    pub const Y: u32 = 0x8000;
}

/// Full controller snapshot sent over the unordered WebRTC data channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PadState {
    pub buttons: u32,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
    pub lt: u8,
    pub rt: u8,
}

impl PadState {
    /// Centred, released neutral controller state.
    pub const fn neutral() -> Self {
        Self {
            buttons: 0,
            lx: 0,
            ly: 0,
            rx: 0,
            ry: 0,
            lt: 0,
            rt: 0,
        }
    }

    /// Applies an 8% radial dead zone to both analogue sticks.
    pub fn with_dead_zone(mut self, dead_zone: f32) -> Self {
        let (lx, ly) = apply_radial_dead_zone(self.lx, self.ly, dead_zone);
        let (rx, ry) = apply_radial_dead_zone(self.rx, self.ry, dead_zone);
        self.lx = lx;
        self.ly = ly;
        self.rx = rx;
        self.ry = ry;
        self
    }

    /// Encodes `(seq, PadState)` into a compact 18-byte little-endian datagram.
    pub fn encode_packet(&self, seq: u32) -> [u8; 18] {
        let mut out = [0u8; 18];
        out[0..4].copy_from_slice(&seq.to_le_bytes());
        out[4..8].copy_from_slice(&self.buttons.to_le_bytes());
        out[8..10].copy_from_slice(&self.lx.to_le_bytes());
        out[10..12].copy_from_slice(&self.ly.to_le_bytes());
        out[12..14].copy_from_slice(&self.rx.to_le_bytes());
        out[14..16].copy_from_slice(&self.ry.to_le_bytes());
        out[16] = self.lt;
        out[17] = self.rt;
        out
    }

    /// Decodes a compact 18-byte datagram into `(seq, PadState)`.
    pub fn decode_packet(buf: &[u8]) -> Option<(u32, Self)> {
        if buf.len() < 18 {
            return None;
        }
        let seq = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let buttons = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
        let lx = i16::from_le_bytes([buf[8], buf[9]]);
        let ly = i16::from_le_bytes([buf[10], buf[11]]);
        let rx = i16::from_le_bytes([buf[12], buf[13]]);
        let ry = i16::from_le_bytes([buf[14], buf[15]]);
        let lt = buf[16];
        let rt = buf[17];
        Some((
            seq,
            Self {
                buttons,
                lx,
                ly,
                rx,
                ry,
                lt,
                rt,
            },
        ))
    }
}

/// Applies a radial dead zone in `[0, 1)` to an `i16` stick pair and rescales smoothly.
pub fn apply_radial_dead_zone(x: i16, y: i16, dead_zone: f32) -> (i16, i16) {
    let dz = dead_zone.clamp(0.0, 0.9);
    let nx = f32::from(x) / 32767.0;
    let ny = f32::from(y) / 32767.0;
    let mag = (nx * nx + ny * ny).sqrt();
    if mag <= dz {
        return (0, 0);
    }
    let scaled = ((mag - dz) / (1.0 - dz)).min(1.0);
    let factor = scaled / mag;
    let ox = (nx * factor * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
    let oy = (ny * factor * 32767.0).round().clamp(-32767.0, 32767.0) as i16;
    (ox, oy)
}

/// Set when the person wants keys instead of a controller, for games that know no gamepads.
pub static AS_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Virtual gamepad output sink.
pub trait Pad: Send {
    fn set(&mut self, s: &PadState);
    fn rumble(&self) -> watch::Receiver<(u8, u8)>;
}

impl Pad for Box<dyn Pad> {
    fn set(&mut self, s: &PadState) {
        (**self).set(s);
    }
    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        (**self).rumble()
    }
}

/// Unordered-packet session wrapper that drops late packets, applies the 8% dead zone,
/// and releases/centres all controls if no packet arrives for 500 ms.
pub struct PadSession<P: Pad> {
    pad: P,
    last_seq: Option<u32>,
    last_received: Option<Instant>,
    current: PadState,
    dead_zone: f32,
    timeout: Duration,
}

impl<P: Pad> PadSession<P> {
    pub fn new(pad: P) -> Self {
        Self {
            pad,
            last_seq: None,
            last_received: None,
            current: PadState::neutral(),
            dead_zone: 0.08,
            timeout: Duration::from_millis(500),
        }
    }

    pub fn pad(&self) -> &P {
        &self.pad
    }

    pub fn pad_mut(&mut self) -> &mut P {
        &mut self.pad
    }

    pub fn current(&self) -> PadState {
        self.current
    }

    /// Feeds a sequenced state arriving at `now`. Returns `false` if dropped as out-of-order.
    pub fn feed(&mut self, seq: u32, state: PadState, now: Instant) -> bool {
        if let Some(prev) = self.last_seq {
            // Handle 32-bit wrap-around cleanly via signed delta.
            let diff = seq.wrapping_sub(prev) as i32;
            if diff <= 0 {
                return false;
            }
        }
        let filtered = state.with_dead_zone(self.dead_zone);
        self.last_seq = Some(seq);
        self.last_received = Some(now);
        self.current = filtered;
        self.pad.set(&filtered);
        true
    }

    /// Checks for timeout (>= 500 ms silent) and releases/centres the pad if expired.
    pub fn tick(&mut self, now: Instant) -> bool {
        if let Some(last) = self.last_received {
            if now.duration_since(last) >= self.timeout && self.current != PadState::neutral() {
                self.current = PadState::neutral();
                self.pad.set(&self.current);
                return true;
            }
        }
        false
    }

    /// Releases everything immediately (e.g. role stop or link drop).
    pub fn release_all(&mut self) {
        self.current = PadState::neutral();
        self.pad.set(&self.current);
    }
}

/// In-memory recording gamepad used for tests and headless environments.
pub struct RecordingPad {
    pub states: Vec<PadState>,
    rumble_tx: watch::Sender<(u8, u8)>,
    rumble_rx: watch::Receiver<(u8, u8)>,
}

impl Default for RecordingPad {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordingPad {
    pub fn new() -> Self {
        let (rumble_tx, rumble_rx) = watch::channel((0, 0));
        Self {
            states: Vec::new(),
            rumble_tx,
            rumble_rx,
        }
    }

    pub fn push_rumble(&self, small: u8, large: u8) {
        let _ = self.rumble_tx.send((small, large));
    }

    pub fn latest(&self) -> PadState {
        self.states
            .last()
            .copied()
            .unwrap_or_else(PadState::neutral)
    }
}

impl Pad for RecordingPad {
    fn set(&mut self, s: &PadState) {
        self.states.push(*s);
    }

    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        self.rumble_rx.clone()
    }
}

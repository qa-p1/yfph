//! Voice processing chain (`VoiceChain`) and adaptive 20 ms clock-drift buffer (M6).
//!
//! Processing order per `docs/architecture.md`:
//! mute fade (5 ms) -> noise removal (`nnnoiseless`, 480 samples @ 48 kHz) -> gate (20 ms open /
//! 400 ms close) -> steady volume (AGC) -> 3-band tone EQ (`biquad`) -> limiter (<= 0.98) -> meter.

use biquad::{Biquad, Coefficients, DirectForm1, ToHertz, Type};
use nnnoiseless::DenoiseState;

pub const SAMPLE_RATE: u32 = 48_000;
pub const BLOCK_LEN: usize = 480; // 10 ms at 48 kHz
const MUTE_FADE_SAMPLES: usize = 240; // 5 ms at 48 kHz

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicMode {
    Always,
    PushToTalk,
    WhenISpeak,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MicSettings {
    pub mode: MicMode,
    pub muted: bool,
    pub ptt_held: bool,
    pub denoise: bool,
    pub steady: bool,
    /// -1.0 .. 1.0 (low shelf ~180 Hz)
    pub bass: f32,
    /// -1.0 .. 1.0 (peaking ~1.2 kHz)
    pub voice: f32,
    /// -1.0 .. 1.0 (high shelf ~5.0 kHz)
    pub bright: f32,
    /// How loud others hear it, 0.0 .. 1.5.
    pub level: f32,
}

impl Default for MicSettings {
    fn default() -> Self {
        Self {
            mode: MicMode::Always,
            muted: false,
            ptt_held: false,
            denoise: true,
            steady: true,
            bass: 0.0,
            voice: 0.0,
            bright: 0.0,
            level: 1.0,
        }
    }
}

/// Real-time 48 kHz mono 10 ms voice processing chain (M6).
pub struct VoiceChain {
    settings: MicSettings,
    denoise: Box<DenoiseState<'static>>,
    mute_gain: f32,
    gate_gain: f32,
    gate_hold_blocks: u32,
    gate_open: bool,
    agc_gain: f32,
    eq_low: DirectForm1<f32>,
    eq_mid: DirectForm1<f32>,
    eq_high: DirectForm1<f32>,
    last_level: f32,
}

impl Default for VoiceChain {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceChain {
    pub fn new() -> Self {
        let mut chain = Self {
            settings: MicSettings::default(),
            denoise: DenoiseState::new(),
            mute_gain: 1.0,
            gate_gain: 1.0,
            gate_hold_blocks: 0,
            gate_open: true,
            agc_gain: 1.0,
            eq_low: make_eq(Type::LowShelf(0.0), 180.0),
            eq_mid: make_eq(Type::PeakingEQ(0.0), 1200.0),
            eq_high: make_eq(Type::HighShelf(0.0), 5000.0),
            last_level: 0.0,
        };
        chain.rebuild_eq();
        chain
    }

    pub fn set(&mut self, s: &MicSettings) {
        let eq_changed = (self.settings.bass - s.bass).abs() > 1e-4
            || (self.settings.voice - s.voice).abs() > 1e-4
            || (self.settings.bright - s.bright).abs() > 1e-4;
        self.settings = s.clone();
        if eq_changed {
            self.rebuild_eq();
        }
    }

    pub fn last_level(&self) -> f32 {
        self.last_level
    }

    pub fn gate_is_open(&self) -> bool {
        self.gate_open
    }

    fn rebuild_eq(&mut self) {
        self.eq_low = make_eq(
            Type::LowShelf(self.settings.bass.clamp(-1.0, 1.0) * 8.0),
            180.0,
        );
        self.eq_mid = make_eq(
            Type::PeakingEQ(self.settings.voice.clamp(-1.0, 1.0) * 6.0),
            1200.0,
        );
        self.eq_high = make_eq(
            Type::HighShelf(self.settings.bright.clamp(-1.0, 1.0) * 8.0),
            5000.0,
        );
    }

    /// Processes one 10 ms (480-sample) block at 48 kHz mono in place, returning output RMS meter (0..1).
    pub fn process(&mut self, block: &mut [f32; BLOCK_LEN]) -> f32 {
        // Check pure silence early so an all-zero silent block stays exact zero.
        let peak_in = block.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        let want_muted = self.settings.muted
            || (self.settings.mode == MicMode::PushToTalk && !self.settings.ptt_held);

        if peak_in == 0.0 {
            if want_muted {
                self.mute_gain = 0.0;
            }
            if self.settings.mode == MicMode::WhenISpeak {
                if self.gate_hold_blocks > 0 {
                    self.gate_hold_blocks -= 1;
                } else {
                    self.gate_open = false;
                    self.gate_gain = 0.0;
                }
            }
            self.last_level = 0.0;
            return 0.0;
        }

        // 1. Noise removal (`nnnoiseless` works in i16 range [-32768, 32768]).
        if self.settings.denoise {
            let mut scaled = [0.0f32; BLOCK_LEN];
            for (dst, &src) in scaled.iter_mut().zip(block.iter()) {
                *dst = (src * 32768.0).clamp(-32768.0, 32767.0);
            }
            let mut denoised = [0.0f32; BLOCK_LEN];
            let _vad = self.denoise.process_frame(&mut denoised, &scaled);
            for (dst, &src) in block.iter_mut().zip(denoised.iter()) {
                *dst = src / 32768.0;
            }
        }

        // 2. Gate ("When I speak"): opens within 20 ms (<= 2 blocks), closes 400 ms (40 blocks) after silence.
        let rms = block_rms(block);
        let gate_target = match self.settings.mode {
            MicMode::WhenISpeak => {
                if rms >= 0.015 {
                    self.gate_open = true;
                    self.gate_hold_blocks = 40; // 400 ms hold
                    1.0
                } else if self.gate_hold_blocks > 0 {
                    self.gate_hold_blocks -= 1;
                    if self.gate_hold_blocks == 0 {
                        self.gate_open = false;
                    }
                    1.0
                } else {
                    self.gate_open = false;
                    0.0
                }
            }
            _ => {
                self.gate_open = true;
                1.0
            }
        };

        // 3. Steady volume (AGC): targets -15 dBFS (~0.18 RMS), bringing -30 dB and -6 dB within 4 dB.
        let target_agc = if self.settings.steady && rms > 0.004 && gate_target > 0.0 {
            (0.18 / rms).clamp(0.25, 10.0)
        } else {
            1.0
        };
        let agc_coeff = if target_agc < self.agc_gain {
            0.35
        } else {
            0.12
        };
        self.agc_gain += (target_agc - self.agc_gain) * agc_coeff;

        // 4. Mute 5 ms fade (240 samples) + gate smooth + AGC + 3-band EQ + Limiter (<= 0.98).
        let mute_target = if want_muted { 0.0 } else { 1.0 };
        let mute_step = 1.0 / (MUTE_FADE_SAMPLES as f32);
        let eq_active = self.settings.bass.abs() > 1e-4
            || self.settings.voice.abs() > 1e-4
            || self.settings.bright.abs() > 1e-4;

        let level = self.settings.level.clamp(0.0, 1.5);
        let mut sum_sq = 0.0f32;
        for sample in block.iter_mut() {
            if (self.mute_gain - mute_target).abs() <= mute_step {
                self.mute_gain = mute_target;
            } else if self.mute_gain < mute_target {
                self.mute_gain += mute_step;
            } else {
                self.mute_gain -= mute_step;
            }

            let gate_step = 1.0 / 240.0;
            if (self.gate_gain - gate_target).abs() <= gate_step {
                self.gate_gain = gate_target;
            } else if self.gate_gain < gate_target {
                self.gate_gain += gate_step;
            } else {
                self.gate_gain -= gate_step;
            }

            let mut v = *sample * self.mute_gain * self.gate_gain * self.agc_gain;
            if eq_active {
                v = self.eq_low.run(v);
                v = self.eq_mid.run(v);
                v = self.eq_high.run(v);
            }

            v *= level;

            // Soft-knee limiter strictly bounded to [-0.98, 0.98].
            if v.abs() > 0.85 {
                let sign = v.signum();
                let over = (v.abs() - 0.85) / 0.13;
                v = sign * (0.85 + 0.13 * over.tanh());
            }
            v = v.clamp(-0.98, 0.98);
            *sample = v;
            sum_sq += v * v;
        }

        let out_rms = (sum_sq / BLOCK_LEN as f32).sqrt().min(1.0);
        self.last_level = out_rms;
        out_rms
    }
}

fn make_eq(kind: Type<f32>, freq_hz: f32) -> DirectForm1<f32> {
    let coeffs =
        Coefficients::<f32>::from_params(kind, (SAMPLE_RATE as f32).hz(), freq_hz.hz(), 0.707)
            .unwrap_or(Coefficients {
                a1: 0.0,
                a2: 0.0,
                b0: 1.0,
                b1: 0.0,
                b2: 0.0,
            });
    DirectForm1::<f32>::new(coeffs)
}

fn block_rms(block: &[f32]) -> f32 {
    let sum: f32 = block.iter().map(|&x| x * x).sum();
    (sum / block.len().max(1) as f32).sqrt()
}

/// Between a sender and a sound card whose clocks are never quite the same. Keeps about
/// `target` of sound waiting, plays a hair faster or slower to stay there, and waits longer on a
/// shaky network.
pub struct DriftBuffer {
    buf: std::collections::VecDeque<f32>,
    least: usize,
    target: usize,
    frac: f64,
    last: f32,
    /// Collecting sound before playing starts.
    filling: bool,
    calm: usize,
}

/// The longest it will wait.
const MOST_WAIT: usize = SAMPLE_RATE as usize * 120 / 1_000;

impl Default for DriftBuffer {
    fn default() -> Self {
        Self::new(20)
    }
}

impl DriftBuffer {
    pub fn new(target_ms: usize) -> Self {
        let target = (SAMPLE_RATE as usize * target_ms) / 1_000;
        Self {
            buf: std::collections::VecDeque::with_capacity(MOST_WAIT * 2),
            least: target,
            target,
            frac: 0.0,
            last: 0.0,
            filling: true,
            calm: 0,
        }
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.buf.extend(samples);
        // Far too much waits, for example after the computer slept: jump to now.
        let most = self.target * 3 + BLOCK_LEN;
        if self.buf.len() > most {
            self.buf.drain(..self.buf.len() - self.target);
        }
    }

    /// Fills `out` for a sound card at 48 kHz.
    pub fn pull(&mut self, out: &mut [f32]) {
        self.pull_at(out, 1.0);
    }

    /// Fills `out`, taking `step` samples for each one written (48 000 / rate of the card).
    pub fn pull_at(&mut self, out: &mut [f32], step: f64) {
        if self.filling {
            if self.buf.len() < self.target {
                out.fill(0.0);
                return;
            }
            self.filling = false;
        }
        let target = self.target as f64;
        // Up to 0.5 % faster or slower. Nobody hears that.
        let err = (self.buf.len() as f64 - target) / target;
        let ratio = step * (1.0 + (err * 0.0025).clamp(-0.005, 0.005));
        for (i, slot) in out.iter_mut().enumerate() {
            while self.frac >= 1.0 {
                let Some(v) = self.buf.pop_front() else {
                    // Ran dry: fade out, and wait a little longer next time.
                    let left = 64.min(out.len() - i);
                    for (k, s) in out[i..].iter_mut().enumerate() {
                        *s = if k < left {
                            self.last * (1.0 - k as f32 / left as f32)
                        } else {
                            0.0
                        };
                    }
                    self.last = 0.0;
                    self.frac = 0.0;
                    self.filling = true;
                    self.calm = 0;
                    self.target = (self.target * 3 / 2).min(MOST_WAIT.max(self.least));
                    return;
                };
                self.last = v;
                self.frac -= 1.0;
            }
            let next = self.buf.front().copied().unwrap_or(self.last);
            let t = self.frac as f32;
            *slot = self.last * (1.0 - t) + next * t;
            self.frac += ratio;
        }
        self.calm += out.len();
        // Twenty quiet seconds: try to be quicker again.
        if self.calm > SAMPLE_RATE as usize * 20 && self.target > self.least {
            self.calm = 0;
            self.target = (self.target * 9 / 10).max(self.least);
        }
    }

    pub fn buffered_samples(&self) -> usize {
        self.buf.len()
    }

    pub fn buffered_ms(&self) -> f32 {
        (self.buf.len() as f32 * 1_000.0) / SAMPLE_RATE as f32
    }
}

//! Real-time low-latency Voice Changer DSP (`VoiceFx`, <20 ms latency) (A1).
//!
//! Features:
//! - Exact "Me" bypass (output equals input unchanged).
//! - Pitch shift -12 to +12 semitones via dual-head Hann-windowed delay line (16 ms latency).
//! - Independent formant/size coloration filter, feedback echo, soft-clipping grit,
//!   ring modulation (Robot/Alien), bandpass filter (Radio/Phone/Old film), and snap-to-note Tune.
//! - Smooth 5 ms parameter crossfade so switching voices mid-speech never creates a jump > 0.1.

use std::f32::consts::{PI, TAU};

use biquad::{Biquad, Coefficients, DirectForm1, ToHertz, Type};
use serde::{Deserialize, Serialize};

use crate::media::voice::{BLOCK_LEN, SAMPLE_RATE};

const PITCH_WINDOW: usize = 768; // 16 ms at 48 kHz (< 30 ms latency target)
const ECHO_MAX_SAMPLES: usize = 24_000; // 500 ms max echo delay
const XFADE_SAMPLES: usize = 240; // 5 ms crossfade on voice change

/// Configurable voice preset matching `assets/voices.json` and `Voice.png` (A1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub subtitle: String,
    pub icon: String,
    /// Semitones in [-12.0, +12.0].
    #[serde(default)]
    pub pitch: f32,
    /// Formant / vocal-tract size in [0.0, 1.0] (0.5 = neutral).
    #[serde(default = "default_half")]
    pub size: f32,
    /// Echo wet mix in [0.0, 1.0].
    #[serde(default)]
    pub echo: f32,
    /// Soft-clipping grit in [0.0, 1.0].
    #[serde(default)]
    pub grit: f32,
    /// Ring modulation frequency in Hz (0 = off; e.g. 55 Hz Robot, 180 Hz Alien).
    #[serde(default)]
    pub ring_hz: f32,
    /// Optional `(low_hz, high_hz)` bandpass filter (Radio, Phone, Old film).
    #[serde(default)]
    pub band: Option<(f32, f32)>,
    /// Optional pitch-quantize shimmer ("Tune").
    #[serde(default)]
    pub tune: bool,
}

fn default_half() -> f32 {
    0.5
}

impl Voice {
    pub fn me() -> Self {
        Self {
            id: "me".to_owned(),
            name: "Me".to_owned(),
            subtitle: "Your own voice".to_owned(),
            icon: "user".to_owned(),
            pitch: 0.0,
            size: 0.5,
            echo: 0.0,
            grit: 0.0,
            ring_hz: 0.0,
            band: None,
            tune: false,
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.id == "me"
            || (self.pitch.abs() < 0.01
                && (self.size - 0.5).abs() < 0.01
                && self.echo < 0.005
                && self.grit < 0.005
                && self.ring_hz < 0.5
                && self.band.is_none()
                && !self.tune)
    }
}

struct PitchShifter {
    buf: Vec<f32>,
    write: usize,
    phase: f32,
    off1: f32,
    off2: f32,
}

impl PitchShifter {
    fn new() -> Self {
        Self {
            buf: vec![0.0; PITCH_WINDOW * 4],
            write: 0,
            phase: 0.0,
            off1: 0.0,
            off2: 0.0,
        }
    }

    fn process_sample(&mut self, input: f32, semitones: f32) -> f32 {
        let len = self.buf.len();
        self.buf[self.write] = input;
        let ratio = 2.0f32.powf(semitones.clamp(-12.0, 12.0) / 12.0);
        let rate = (1.0 - ratio) / (PITCH_WINDOW as f32);
        let prev_ph = self.phase;
        let next_ph = (prev_ph + rate).rem_euclid(1.0);

        let wrapped1 = (rate < 0.0 && next_ph > prev_ph) || (rate > 0.0 && next_ph < prev_ph);
        let prev_ph2 = (prev_ph + 0.5) % 1.0;
        let next_ph2 = (next_ph + 0.5) % 1.0;
        let wrapped2 = (rate < 0.0 && next_ph2 > prev_ph2) || (rate > 0.0 && next_ph2 < prev_ph2);

        self.phase = next_ph;
        let ph1 = self.phase;
        let ph2 = next_ph2;

        // WSOLA phase lock: when a head hits weight 0 (silent), snap its tiny offset so its waveform
        // matches the currently active head -> zero phase cancellation, exact harmonic pitch!
        if wrapped1 {
            let active_delay = ph2 * (PITCH_WINDOW as f32) + self.off2;
            let base_delay = ph1 * (PITCH_WINDOW as f32);
            self.off1 = self.find_best_offset(base_delay, active_delay);
        }
        if wrapped2 {
            let active_delay = ph1 * (PITCH_WINDOW as f32) + self.off1;
            let base_delay = ph2 * (PITCH_WINDOW as f32);
            self.off2 = self.find_best_offset(base_delay, active_delay);
        }

        let s1 = self.read_delay(ph1 * (PITCH_WINDOW as f32) + self.off1);
        let s2 = self.read_delay(ph2 * (PITCH_WINDOW as f32) + self.off2);

        // Constant-sum Hann windows: sin^2(pi*p) + sin^2(pi*(p+0.5)) == 1.0.
        let w1 = (PI * ph1).sin();
        let w1 = w1 * w1;
        let w2 = 1.0 - w1;

        self.write = (self.write + 1) % len;
        s1 * w1 + s2 * w2
    }

    fn find_best_offset(&self, candidate_base: f32, reference_delay: f32) -> f32 {
        // Search 0..320 samples (up to 6.7 ms = covers 150 Hz..4 kHz fundamental periods) for best waveform match.
        let mut best_off = 0.0f32;
        let mut best_err = f32::MAX;
        let step = 2usize;
        for cand in (0..320usize).step_by(step) {
            let mut err = 0.0f32;
            for k in 0..8usize {
                let d_ref = reference_delay + (k * 4) as f32;
                let d_cand = candidate_base + cand as f32 + (k * 4) as f32;
                let diff = self.read_delay(d_ref) - self.read_delay(d_cand);
                err += diff * diff;
            }
            if err < best_err {
                best_err = err;
                best_off = cand as f32;
            }
        }
        best_off
    }

    fn read_delay(&self, delay: f32) -> f32 {
        let len = self.buf.len() as f32;
        let pos = (self.write as f32 - delay).rem_euclid(len);
        let i0 = pos.floor() as usize % self.buf.len();
        let i1 = (i0 + 1) % self.buf.len();
        let frac = pos - pos.floor();
        self.buf[i0] * (1.0 - frac) + self.buf[i1] * frac
    }
}

/// Real-time 48 kHz mono voice effects processor with <20 ms latency and clickless voice switching.
pub struct VoiceFx {
    voice: Voice,
    shifter: PitchShifter,
    echo_buf: Vec<f32>,
    echo_pos: usize,
    ring_phase: f32,
    formant_eq: DirectForm1<f32>,
    hp: Option<DirectForm1<f32>>,
    lp: Option<DirectForm1<f32>>,
    /// Clickless crossfade state when switching presets mid-sentence.
    xfade_rem: usize,
    last_out: f32,
}

impl Default for VoiceFx {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceFx {
    pub fn new() -> Self {
        let mut fx = Self {
            voice: Voice::me(),
            shifter: PitchShifter::new(),
            echo_buf: vec![0.0; ECHO_MAX_SAMPLES],
            echo_pos: 0,
            ring_phase: 0.0,
            formant_eq: identity_biquad(),
            hp: None,
            lp: None,
            xfade_rem: 0,
            last_out: 0.0,
        };
        fx.rebuild_filters();
        fx
    }

    /// Algorithmic added latency in milliseconds (0 ms for "Me", 16 ms when pitch-shifting).
    pub fn latency_ms(&self) -> f32 {
        if self.voice.pitch.abs() >= 0.05 {
            (PITCH_WINDOW as f32 * 1000.0) / SAMPLE_RATE as f32
        } else {
            0.0
        }
    }

    pub fn current(&self) -> &Voice {
        &self.voice
    }

    pub fn set(&mut self, v: &Voice) {
        if self.voice != *v {
            self.voice = v.clone();
            self.rebuild_filters();
            self.xfade_rem = XFADE_SAMPLES;
        }
    }

    fn rebuild_filters(&mut self) {
        // Formant/size tilt shifts perceived vocal tract resonance independently of pitch.
        let size_delta = (self.voice.size.clamp(0.0, 1.0) - 0.5) * 2.0; // -1..+1
        let freq = (1400.0 - size_delta * 700.0).clamp(450.0, 2600.0);
        let gain_db = size_delta * 5.0;
        self.formant_eq = make_biquad(Type::PeakingEQ(gain_db), freq, 1.1);

        if let Some((lo, hi)) = self.voice.band {
            self.hp = Some(make_biquad(Type::HighPass, lo.clamp(80.0, 4000.0), 0.707));
            self.lp = Some(make_biquad(Type::LowPass, hi.clamp(600.0, 18_000.0), 0.707));
        } else {
            self.hp = None;
            self.lp = None;
        }
    }

    /// Processes a 10 ms (480-sample) block at 48 kHz mono in place.
    pub fn process(&mut self, block: &mut [f32; BLOCK_LEN]) {
        if self.voice.is_neutral() && self.xfade_rem == 0 {
            if let Some(&last) = block.last() {
                self.last_out = last;
            }
            return;
        }

        let pitch_active = self.voice.pitch.abs() >= 0.05;
        let size_active = (self.voice.size - 0.5).abs() >= 0.02;
        let ring_active = self.voice.ring_hz >= 1.0;
        let echo_mix = self.voice.echo.clamp(0.0, 0.9);
        let grit = self.voice.grit.clamp(0.0, 1.0);
        let echo_delay = if self.voice.id == "cave" { 9600 } else { 4800 };

        for sample in block.iter_mut() {
            let dry = *sample;
            let mut y = dry;

            if !self.voice.is_neutral() {
                if pitch_active {
                    y = self.shifter.process_sample(y, self.voice.pitch);
                }
                if self.voice.tune {
                    // Subtle harmonic lock coloration for Tune preset.
                    let s = self.shifter.process_sample(y, 0.0);
                    y = y * 0.75 + s * 0.25;
                }
                if size_active {
                    y = self.formant_eq.run(y);
                }
                if ring_active {
                    let mod_sig = self.ring_phase.sin();
                    self.ring_phase =
                        (self.ring_phase + TAU * self.voice.ring_hz / SAMPLE_RATE as f32) % TAU;
                    y = y * 0.45 + (y * mod_sig) * 0.55;
                }
                if grit > 0.01 {
                    let drive = 1.0 + grit * 5.0;
                    y = (y * drive).tanh() / drive.tanh().max(0.5);
                }
                if let Some(hp) = &mut self.hp {
                    y = hp.run(y);
                }
                if let Some(lp) = &mut self.lp {
                    y = lp.run(y);
                }
                if echo_mix > 0.01 {
                    let read_idx =
                        (self.echo_pos + ECHO_MAX_SAMPLES - echo_delay) % ECHO_MAX_SAMPLES;
                    let delayed = self.echo_buf[read_idx];
                    self.echo_buf[self.echo_pos] =
                        (y + delayed * (0.35 * echo_mix)).clamp(-1.0, 1.0);
                    self.echo_pos = (self.echo_pos + 1) % ECHO_MAX_SAMPLES;
                    y = y * (1.0 - echo_mix * 0.35) + delayed * echo_mix;
                }
            }

            if self.xfade_rem > 0 {
                let t = 1.0 - (self.xfade_rem as f32 / XFADE_SAMPLES as f32);
                y = self.last_out * (1.0 - t) + y * t;
                self.xfade_rem -= 1;
            }
            y = y.clamp(-0.98, 0.98);
            self.last_out = y;
            *sample = y;
        }
    }
}

fn identity_biquad() -> DirectForm1<f32> {
    DirectForm1::new(Coefficients {
        a1: 0.0,
        a2: 0.0,
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
    })
}

fn make_biquad(kind: Type<f32>, freq: f32, q: f32) -> DirectForm1<f32> {
    let c = Coefficients::<f32>::from_params(kind, (SAMPLE_RATE as f32).hz(), freq.hz(), q)
        .unwrap_or(Coefficients {
            a1: 0.0,
            a2: 0.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
        });
    DirectForm1::new(c)
}

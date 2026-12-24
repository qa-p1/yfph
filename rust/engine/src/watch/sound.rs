//! Hears a baby cry, a dog bark, a cat, breaking glass and alarms.

use std::path::Path;

use crate::vision::net::Net;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    Alarm,
    Glass,
    Cry,
    Bark,
    Meow,
}

/// Which answers of the model belong together, how sure it must be, and for how many looks. The
/// answers of an alarm are added up, because the model never decides which kind it is.
const WHAT: [(Heard, &[usize], f32, u32); 5] = [
    // Alarm, smoke detector, fire alarm, beeps. A microwave oven is done sooner.
    (Heard::Alarm, &[382, 393, 394, 475], 0.7, 6),
    // Glass, breaking and shattering glass.
    (Heard::Glass, &[435, 437], 0.6, 1),
    // Crying and sobbing, baby cry, whimper.
    (Heard::Cry, &[19, 20, 21], 0.5, 2),
    // Dog, bark, yip, howl.
    (Heard::Bark, &[69, 70, 71, 72], 0.55, 1),
    // Cat, meow.
    (Heard::Meow, &[76, 78], 0.6, 1),
];

/// The model listens to not quite a second of 16 kHz at a time.
const LONG: usize = 15_600;
const STEP: usize = LONG / 2;

pub struct SoundWatch {
    net: Net,
    /// 16 kHz.
    pcm: Vec<f32>,
    /// What is left of a group of three samples of 48 kHz.
    rest: Vec<f32>,
    runs: [u32; WHAT.len()],
}

impl SoundWatch {
    pub fn open(models: &Path) -> Result<Self, String> {
        Ok(Self {
            net: Net::open(models, "sounds.onnx")?,
            pcm: Vec::new(),
            rest: Vec::new(),
            runs: [0; WHAT.len()],
        })
    }

    /// Takes one channel of 48 kHz sound and says what it heard, about twice a second.
    pub fn feed(&mut self, mono: &[f32]) -> Vec<Heard> {
        self.rest.extend_from_slice(mono);
        let whole = self.rest.len() / 3 * 3;
        self.pcm.extend(
            self.rest[..whole]
                .chunks_exact(3)
                .map(|c| (c[0] + c[1] + c[2]) / 3.0),
        );
        self.rest.drain(..whole);
        let mut out = Vec::new();
        while self.pcm.len() >= LONG {
            let now: Vec<f32> = self.pcm[..LONG].to_vec();
            self.pcm.drain(..STEP);
            // Nothing to ask in a silent room, which is most of the night.
            if now.iter().fold(0f32, |m, v| m.max(v.abs())) < 0.01 {
                self.runs = [0; WHAT.len()];
                continue;
            }
            let Some(said) = self.net.run(&[LONG], now) else {
                continue;
            };
            let Some(said) = said.first() else { continue };
            for (n, (what, which, sure, looks)) in WHAT.iter().enumerate() {
                let all = which.iter().filter_map(|&i| said.get(i));
                let p = if *what == Heard::Alarm {
                    all.sum()
                } else {
                    all.fold(0f32, |m, &v| m.max(v))
                };
                // One look without it does not make it start anew. Very sure counts twice.
                self.runs[n] = if p >= *sure {
                    (self.runs[n] + 1 + u32::from(p > 0.72 && *looks == 2)).min(*looks + 1)
                } else {
                    self.runs[n].saturating_sub(1)
                };
                if p < *sure {
                    continue;
                }
                if self.runs[n] >= *looks {
                    out.push(*what);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> SoundWatch {
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
        SoundWatch::open(&models).expect("the model")
    }

    #[test]
    fn silence_hum_and_noise_are_nothing() {
        let mut s = open();
        assert_eq!(s.feed(&vec![0.0; 96_000]), []);
        let hum: Vec<f32> = (0..96_000)
            .map(|n| (n as f32 * 100.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.2)
            .collect();
        assert_eq!(s.feed(&hum), []);
        let mut r = 1u32;
        let noise: Vec<f32> = (0..96_000)
            .map(|_| {
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                (r % 2_000) as f32 / 10_000.0 - 0.1
            })
            .collect();
        assert_eq!(s.feed(&noise), []);
    }

    #[test]
    fn a_smoke_alarm_is_heard() {
        // Three beeps of 3.1 kHz, a pause, and again.
        let beeps: Vec<f32> = (0..48_000 * 6)
            .map(|n| {
                let t = n as f32 / 48_000.0;
                let on = (t % 3.0) < 2.4 && (t % 0.8) < 0.45;
                let s = (t * 3_100.0 * std::f32::consts::TAU).sin();
                if on {
                    s.signum() * 0.25 + s * 0.2
                } else {
                    0.0
                }
            })
            .collect();
        assert!(open().feed(&beeps).contains(&Heard::Alarm));
    }

    /// With `YFPH_SOUNDS=folder` it says what it hears in the WAV files there.
    #[test]
    fn own_recordings() {
        let Some(dir) = std::env::var_os("YFPH_SOUNDS") else {
            return;
        };
        for f in std::fs::read_dir(dir).expect("folder").flatten() {
            if f.path().extension().is_none_or(|e| e != "wav") {
                continue;
            }
            let d = crate::media::decode::load_mono(&f.path(), 60).expect("sound");
            println!("{:?}: {:?}", f.file_name(), open().feed(&d));
        }
    }
}

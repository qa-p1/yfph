//! The sounds of the pads and the piano. They are calculated, so the app brings no recordings.

use std::f32::consts::TAU;

use super::RATE;

/// Noise that is the same every time.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// A filter with a corner that may move: low, band and high part of a sound.
#[derive(Default, Clone, Copy)]
pub struct Filter {
    low: f32,
    band: f32,
}

impl Filter {
    pub fn run(&mut self, x: f32, hz: f32, sharp: f32) -> (f32, f32, f32) {
        let g = (std::f32::consts::PI * (hz / RATE).min(0.45)).tan();
        let k = 1.0 / sharp.max(0.3);
        let a = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.low;
        let v1 = a * self.band + a * g * v3;
        let v2 = self.low + g * v1;
        self.band = 2.0 * v1 - self.band;
        self.low = 2.0 * v2 - self.low;
        (v2, v1, x - k * v1 - v2)
    }
}

pub fn hz(note: u8) -> f32 {
    440.0 * 2f32.powf((f32::from(note) - 69.0) / 12.0)
}

/// `secs` long, from a function of the time.
fn make(secs: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let n = (secs * RATE) as usize;
    let end = (0.004 * RATE) as usize;
    let mut out: Vec<f32> = (0..n).map(|i| f(i as f32 / RATE)).collect();
    // No click at the end.
    for (i, s) in out.iter_mut().rev().take(end).enumerate() {
        *s *= i as f32 / end as f32;
    }
    out
}

/// All sounds are about equally loud.
fn level(mut v: Vec<f32>, to: f32) -> Vec<f32> {
    let top = v.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
    for s in &mut v {
        *s *= to / top;
    }
    v
}

/// A tone whose pitch falls or rises from one to another.
fn sweep(secs: f32, from: f32, to: f32, fast: f32, fade: f32) -> Vec<f32> {
    let mut phase = 0.0f32;
    make(secs, |t| {
        phase += (to + (from - to) * (-t * fast).exp()) / RATE;
        (phase * TAU).sin() * (-t * fade).exp()
    })
}

fn metal(secs: f32, over: f32, fade: f32, noise: f32) -> Vec<f32> {
    let (mut n, mut f) = (Noise(77), Filter::default());
    make(secs, |t| {
        let tones: f32 = [205.3f32, 369.6, 304.4, 522.7, 800.0, 540.0]
            .iter()
            .map(|h| (t * h * 1.6).fract() - 0.5)
            .map(f32::signum)
            .sum::<f32>()
            / 6.0;
        let x = tones * (1.0 - noise) + n.next() * noise;
        f.run(x, over, 0.8).2 * (-t * fade).exp()
    })
}

fn snare() -> Vec<f32> {
    let (mut n, mut f) = (Noise(5), Filter::default());
    make(0.28, |t| {
        let body = (t * 185.0 * TAU).sin() * (-t * 28.0).exp()
            + (t * 330.0 * TAU).sin() * 0.5 * (-t * 40.0).exp();
        body * 0.7 + f.run(n.next(), 1_600.0, 0.7).2 * 0.8 * (-t * 17.0).exp()
    })
}

fn clap() -> Vec<f32> {
    let (mut n, mut f) = (Noise(9), Filter::default());
    make(0.32, |t| {
        let hands: f32 = [0.0, 0.011, 0.022]
            .iter()
            .filter(|at| t >= **at)
            .map(|at| (-(t - at) * 160.0).exp())
            .sum();
        let room = if t > 0.03 {
            (-(t - 0.03) * 15.0).exp() * 0.7
        } else {
            0.0
        };
        f.run(n.next(), 1_250.0, 1.6).1 * (hands + room)
    })
}

fn shaker() -> Vec<f32> {
    let (mut n, mut f) = (Noise(21), Filter::default());
    make(0.13, |t| {
        let shape = if t < 0.035 {
            t / 0.035
        } else {
            (-(t - 0.035) * 45.0).exp()
        };
        f.run(n.next(), 5_500.0, 1.0).2 * shape
    })
}

fn bass(note: u8) -> Vec<f32> {
    let (h, mut f, mut phase) = (hz(note), Filter::default(), 0.0f32);
    make(1.1, |t| {
        phase = (phase + h / RATE).fract();
        let x = (phase * 2.0 - 1.0) * 0.6 + (phase * TAU).sin() * 0.7;
        let open = 160.0 + 1_900.0 * (-t * 7.0).exp();
        f.run(x, open, 1.4).0 * (t * 300.0).min(1.0) * (-t * 2.4).exp()
    })
}

/// A sung vowel: a buzz through three places where a mouth rings.
fn vox(h: f32, from: [f32; 3], to: [f32; 3], secs: f32) -> Vec<f32> {
    let (mut phase, mut f) = (0.0f32, [Filter::default(); 3]);
    let mut n = Noise(3);
    make(secs, |t| {
        let wobble = 1.0 + 0.012 * (t * 5.5 * TAU).sin() * (t * 4.0).min(1.0);
        phase = (phase + h * wobble / RATE).fract();
        let buzz = (1.0 - phase).powi(3) * 2.0 - 0.5 + n.next() * 0.04;
        let way = (t / secs * 2.2).min(1.0);
        let x: f32 = (0..3)
            .map(|i| {
                let at = from[i] + (to[i] - from[i]) * way;
                f[i].run(buzz, at, 9.0).1 * [1.0, 0.7, 0.35][i]
            })
            .sum();
        x * (t * 35.0).min(1.0) * ((secs - t) * 9.0).min(1.0)
    })
}

fn riser(secs: f32) -> Vec<f32> {
    let (mut n, mut f, mut phase) = (Noise(33), Filter::default(), 0.0f32);
    make(secs, |t| {
        let way = t / secs;
        phase = (phase + 110.0 * 2f32.powf(way * 3.0) / RATE).fract();
        let air = f.run(n.next(), 300.0 * 2f32.powf(way * 4.6), 2.5).1;
        (air + (phase * 2.0 - 1.0) * 0.22) * way.powf(1.4)
    })
}

fn drop() -> Vec<f32> {
    let hit = metal(1.6, 2_500.0, 3.0, 0.8);
    sweep(1.6, 420.0, 34.0, 4.5, 1.6)
        .iter()
        .zip(hit)
        .map(|(a, b)| a + b * 0.25)
        .collect()
}

/// The sound of a pad. Only the bass listens to `note`, and only the riser to `tempo`.
pub fn pad(at: usize, note: u8, tempo: f32) -> Vec<f32> {
    match at {
        0 => level(sweep(0.42, 190.0, 47.0, 34.0, 7.5), 0.95),
        1 => level(snare(), 0.75),
        2 => level(metal(0.09, 7_500.0, 55.0, 0.35), 0.4),
        3 => level(clap(), 0.7),
        4 => level(sweep(0.5, 210.0, 98.0, 16.0, 7.0), 0.8),
        5 => level(
            make(0.06, |t| {
                ((t * 1_720.0 * TAU).sin() + (t * 540.0 * TAU).sin()) * (-t * 95.0).exp()
            }),
            0.55,
        ),
        6 => level(shaker(), 0.35),
        7 => level(metal(1.9, 4_200.0, 2.4, 0.7), 0.5),
        8..=10 => level(bass(note), 0.8),
        11 => level(drop(), 0.9),
        12 => level(
            vox(
                220.0,
                [730.0, 1_090.0, 2_440.0],
                [730.0, 1_090.0, 2_440.0],
                0.9,
            ),
            0.6,
        ),
        13 => level(
            vox(
                293.7,
                [530.0, 1_840.0, 2_480.0],
                [300.0, 870.0, 2_240.0],
                0.7,
            ),
            0.6,
        ),
        // One bar.
        14 => level(riser(240.0 / tempo.clamp(40.0, 240.0)), 0.6),
        _ => Vec::new(),
    }
}

/// One key of the piano. High keys are shorter, like on a real one.
pub fn piano(note: u8) -> Vec<f32> {
    let h = hz(note);
    let long = (5.0 - f32::from(note) / 28.0).clamp(0.8, 4.0);
    // Turning pointers instead of a sine for every sample.
    let mut parts: Vec<([f32; 2], [f32; 2], f32)> = (1..=9)
        .map(|k| k as f32)
        .map(|k| (k, h * k * (1.0 + 0.000_35 * k * k).sqrt()))
        .filter(|(_, f)| *f < 17_000.0)
        .map(|(k, f)| {
            let (s, c) = (f / RATE * TAU).sin_cos();
            let fade = (-(1.1 + k * 0.55) * (h / 262.0).powf(0.45) / RATE).exp();
            let loud = (-0.42 * (k - 1.0)).exp() * if k == 7.0 { 0.3 } else { 1.0 };
            ([0.0, loud], [s * fade, c * fade], 0.0)
        })
        .collect();
    let (mut n, mut f) = (Noise(11), Filter::default());
    let out = make(long, |t| {
        let tone: f32 = parts
            .iter_mut()
            .map(|(p, by, _)| {
                *p = [p[0] * by[1] + p[1] * by[0], p[1] * by[1] - p[0] * by[0]];
                p[0]
            })
            .sum();
        let hammer = f.run(n.next(), 900.0, 1.0).0 * (-t * 90.0).exp() * 0.25;
        (tone + hammer) * (t * 700.0).min(1.0)
    });
    level(out, 0.55)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How strong one tone is in a sound.
    fn strength(pcm: &[f32], hz: f32) -> f32 {
        let (s, c) = pcm.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, v)| {
            let a = i as f32 * hz / RATE * TAU;
            (s + v * a.sin(), c + v * a.cos())
        });
        (s * s + c * c).sqrt() / pcm.len() as f32
    }

    #[test]
    fn every_sound_can_be_heard_and_ends_without_a_click() {
        for at in 0..15 {
            let s = pad(at, 36, 120.0);
            let top = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((0.3..=0.96).contains(&top), "pad {at}: {top}");
            assert!(s.iter().all(|v| v.is_finite()), "pad {at}");
            assert!(s.last().is_some_and(|v| v.abs() < 0.01), "pad {at}");
        }
    }

    #[test]
    fn the_piano_and_the_bass_are_in_tune() {
        for note in [48, 60, 69, 84] {
            let s = &piano(note)[4_800..24_000];
            let own = strength(s, hz(note));
            assert!(own > 4.0 * strength(s, hz(note + 1)), "{note}");
            assert!(own > 4.0 * strength(s, hz(note - 1)), "{note}");
        }
        let b = pad(8, 39, 120.0);
        assert!(strength(&b[..24_000], hz(39)) > 3.0 * strength(&b[..24_000], hz(41)));
    }
}

//! The computer's sound for one phone: all of it, or one side of a room of phones.

use std::collections::VecDeque;

use serde_json::Value;
use yfph_core::model::JsonMap;

use crate::media::rtc::SoundSender;

/// The longest wait for phones that are slower.
const MOST_MS: f64 = 1_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Place {
    #[default]
    All,
    Left,
    Right,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EarWish {
    pub place: Place,
    pub delay_ms: f64,
}

impl EarWish {
    pub fn of(s: &JsonMap) -> Self {
        Self {
            place: match s.get("place").and_then(Value::as_str) {
                Some("left") => Place::Left,
                Some("right") => Place::Right,
                Some("back") => Place::Back,
                _ => Place::All,
            },
            delay_ms: s
                .get("delay_ms")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .clamp(0.0, MOST_MS),
        }
    }
}

/// Picks a side and waits. Separate from the network, so that it can be tested.
#[derive(Default)]
pub struct Shape {
    wish: EarWish,
    late: VecDeque<f32>,
}

impl Shape {
    pub fn set(&mut self, wish: EarWish) {
        let want = (wish.delay_ms * 48.0) as usize * 2;
        while self.late.len() > want {
            self.late.pop_front();
        }
        while self.late.len() < want {
            self.late.push_front(0.0);
        }
        self.wish = wish;
    }

    pub fn run(&mut self, stereo: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(stereo.len());
        for s in stereo.as_chunks::<2>().0 {
            let v = match self.wish.place {
                Place::All => *s,
                Place::Left => [s[0]; 2],
                Place::Right => [s[1]; 2],
                // What is not in the middle, a little softer: room, not voices.
                Place::Back => {
                    let side = (s[0] - s[1]) * 0.5;
                    let both = (s[0] + s[1]) * 0.15;
                    [side + both, both - side]
                }
            };
            self.late.extend(v);
            out.extend(self.late.drain(..2));
        }
        out
    }
}

pub struct Ear {
    sender: SoundSender,
    shape: Shape,
    /// Played instead of everything else, to find out how late this phone is.
    test: Option<VecDeque<f32>>,
}

impl Ear {
    pub fn new(sender: SoundSender, wish: EarWish) -> Self {
        let mut shape = Shape::default();
        shape.set(wish);
        Self {
            sender,
            shape,
            test: None,
        }
    }

    pub fn set(&mut self, wish: EarWish) {
        if self.shape.wish != wish {
            self.shape.set(wish);
        }
    }

    pub fn push(&mut self, stereo: &[f32]) {
        let _ = match &mut self.test {
            Some(t) => {
                let mut out = Vec::with_capacity(stereo.len());
                for _ in 0..stereo.len() / 2 {
                    let v = t.pop_front().unwrap_or(0.0);
                    out.extend([v, v]);
                }
                self.sender.push(&out)
            }
            None => self.sender.push(&self.shape.run(stereo)),
        };
    }

    /// `None` ends the test.
    pub fn test(&mut self, mono: Option<Vec<f32>>) {
        self.test = mono.map(Into::into);
    }
}

/// A short rising tone that is easy to find again in a recording.
pub fn chirp() -> Vec<f32> {
    let n = 48_000 / 5;
    (0..n)
        .map(|i| {
            let t = i as f32 / 48_000.0;
            let whole = n as f32 / 48_000.0;
            let phase =
                std::f32::consts::TAU * (900.0 * t + (3_600.0 - 900.0) * t * t / 2.0 / whole);
            let edge = (t.min(whole - t) * 100.0).min(1.0);
            phase.sin() * 0.6 * edge
        })
        .collect()
}

/// Where the tone starts in a recording, in samples, when it is really in there.
pub fn find(recording: &[f32], tone: &[f32]) -> Option<usize> {
    // Every fourth sample is enough for a quarter of a millisecond and sixteen times faster.
    const EACH: usize = 4;
    let small = |v: &[f32]| -> Vec<f32> {
        v.chunks(EACH)
            .map(|c| c.iter().sum::<f32>() / c.len() as f32)
            .collect()
    };
    let (r, t) = (small(recording), small(tone));
    if r.len() <= t.len() {
        return None;
    }
    let tone_power = t.iter().map(|v| v * v).sum::<f32>().sqrt();
    let mut best = (0, 0f32);
    let mut power: f32 = r[..t.len()].iter().map(|v| v * v).sum();
    for at in 0..r.len() - t.len() {
        let hit: f32 = r[at..at + t.len()].iter().zip(&t).map(|(a, b)| a * b).sum();
        let score = hit.abs() / (tone_power * power.max(1e-6).sqrt());
        if score > best.1 {
            best = (at, score);
        }
        power += r[at + t.len()].powi(2) - r[at].powi(2);
    }
    (best.1 > 0.25).then_some(best.0 * EACH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_and_a_wait() {
        let mut s = Shape::default();
        s.set(EarWish {
            place: Place::Right,
            delay_ms: 1.0,
        });
        let out = s.run(&[0.1, 0.9].repeat(100));
        assert_eq!(&out[..96], &[0.0; 96]);
        assert_eq!(out[96], 0.9);
        assert_eq!(out[97], 0.9);
    }

    #[test]
    fn the_tone_is_found_in_a_noisy_room() {
        let tone = chirp();
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as f32 / 65_536.0 - 0.5
        };
        let mut room: Vec<f32> = (0..96_000).map(|_| noise() * 0.1).collect();
        for (i, v) in tone.iter().enumerate() {
            room[30_000 + i] += v * 0.15;
        }
        let at = find(&room, &tone).unwrap();
        assert!(at.abs_diff(30_000) < 48, "{at}");
        let empty: Vec<f32> = (0..96_000).map(|_| noise() * 0.1).collect();
        assert_eq!(find(&empty, &tone), None);
    }
}

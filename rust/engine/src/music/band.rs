//! Everything that sounds at once: the notes, the two decks, the filter and the room.

use std::sync::Arc;

use super::decks::Deck;
use super::synth::Filter;

struct Voice {
    pcm: Arc<Vec<f32>>,
    at: usize,
    loud: f32,
    left: f32,
    tag: u64,
    /// Falls to zero after the key was let go.
    let_go: Option<f32>,
}

/// More would only cost time.
const MOST_VOICES: usize = 40;

pub struct Band {
    voices: Vec<Voice>,
    pub decks: [Deck; 2],
    /// 0 is the left deck, 1 the right one.
    pub cross: f32,
    /// How much is taken away, from 0 to 1.
    pub filter: f32,
    pub reverb: f32,
    corner: f32,
    sieve: [[Filter; 2]; 2],
    room: [Room; 2],
    wet: f32,
}

impl Default for Band {
    fn default() -> Self {
        Self {
            voices: Vec::new(),
            decks: [Deck::new(), Deck::new()],
            cross: 0.5,
            filter: 0.0,
            reverb: 0.0,
            corner: 1.0,
            sieve: Default::default(),
            room: [Room::new(0), Room::new(25)],
            wet: 0.0,
        }
    }
}

impl Band {
    /// `tag` is used to let it go later. `side` is -1 for left and 1 for right.
    pub fn start(&mut self, pcm: Arc<Vec<f32>>, loud: f32, side: f32, tag: u64) {
        if self.voices.len() >= MOST_VOICES {
            self.voices.remove(0);
        }
        self.voices.push(Voice {
            pcm,
            at: 0,
            loud,
            left: 0.5 - side * 0.5,
            tag,
            let_go: None,
        });
    }

    pub fn let_go(&mut self, tag: u64) {
        for v in self.voices.iter_mut().filter(|v| v.tag == tag) {
            v.let_go.get_or_insert(1.0);
        }
    }

    pub fn is_quiet(&self) -> bool {
        self.voices.is_empty() && self.decks.iter().all(|d| !d.plays)
    }

    /// Fills interleaved stereo at 48 kHz.
    pub fn fill(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        // Both decks are at full loudness in the middle.
        let sides = [
            ((1.0 - self.cross) * 2.0).min(1.0),
            (self.cross * 2.0).min(1.0),
        ];
        for (d, s) in self.decks.iter_mut().zip(sides) {
            d.mix(out, s * 0.9);
        }
        for v in &mut self.voices {
            let gains = [(v.left * 2.0).min(1.0), ((1.0 - v.left) * 2.0).min(1.0)];
            for (f, s) in out.chunks_exact_mut(2).zip(&v.pcm[v.at..]) {
                let mut x = s * v.loud;
                if let Some(g) = v.let_go.as_mut() {
                    *g *= 0.999_3;
                    x *= *g;
                }
                f[0] += x * gains[0];
                f[1] += x * gains[1];
            }
            v.at = (v.at + out.len() / 2).min(v.pcm.len());
        }
        self.voices
            .retain(|v| v.at < v.pcm.len() && v.let_go.is_none_or(|g| g > 0.001));
        for f in out.chunks_exact_mut(2) {
            self.corner += (1.0 - self.filter - self.corner) * 0.002;
            self.wet += (self.reverb - self.wet) * 0.002;
            if self.corner < 0.995 {
                let hz = 120.0 * 150f32.powf(self.corner);
                for (x, two) in f.iter_mut().zip(&mut self.sieve) {
                    *x = two[0].run(*x, hz, 0.6).0;
                    *x = two[1].run(*x, hz, 1.2).0;
                }
            }
            // The room always listens, so that turning it up does not begin with old sound.
            let into = (f[0] + f[1]) * 0.5;
            for (x, r) in f.iter_mut().zip(&mut self.room) {
                *x += r.run(into) * self.wet;
                // Many notes at once are squeezed, not cut.
                *x = soft(*x * 0.8);
            }
        }
    }
}

/// Straight up to 0.6, then rounder, and never over 1.
fn soft(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.6 {
        x
    } else {
        (0.6 + 0.4 * ((a - 0.6) / 0.4).tanh()).copysign(x)
    }
}

/// The echoes of a room, for one ear.
struct Room {
    combs: Vec<(Vec<f32>, usize, f32)>,
    spread: Vec<(Vec<f32>, usize)>,
}

impl Room {
    fn new(off: usize) -> Self {
        let long = |n: usize| (n + off) * 48 / 44;
        Self {
            combs: [1_116, 1_188, 1_277, 1_356, 1_422, 1_557]
                .map(|n| (vec![0.0; long(n)], 0, 0.0))
                .to_vec(),
            spread: [556, 441, 341].map(|n| (vec![0.0; long(n)], 0)).to_vec(),
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let mut out = 0.0;
        for (buf, i, dull) in &mut self.combs {
            let y = buf[*i];
            // Walls take the high tones first.
            *dull = y * 0.75 + *dull * 0.25;
            buf[*i] = x * 0.12 + *dull * 0.84;
            *i = (*i + 1) % buf.len();
            out += y;
        }
        for (buf, i) in &mut self.spread {
            let y = buf[*i];
            buf[*i] = out + y * 0.5;
            *i = (*i + 1) % buf.len();
            out = y - out * 0.5;
        }
        out
    }
}

/// Which side a pad or key is on.
pub fn side_of_key(note: u8) -> f32 {
    ((f32::from(note) - 60.0) / 60.0).clamp(-0.5, 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::{synth, RATE};

    fn loudness(p: &[f32]) -> f32 {
        (p.iter().map(|v| v * v).sum::<f32>() / p.len() as f32).sqrt()
    }

    fn play(b: &mut Band, secs: f32) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..(secs * RATE / 256.0) as usize {
            let mut block = [0.0; 512];
            b.fill(&mut block);
            out.extend(block);
        }
        out
    }

    #[test]
    fn a_key_that_is_let_go_ends_and_many_never_break() {
        let mut b = Band::default();
        let key = Arc::new(synth::piano(60));
        b.start(Arc::clone(&key), 1.0, 0.0, 7);
        assert!(loudness(&play(&mut b, 0.2)) > 0.05);
        b.let_go(7);
        play(&mut b, 0.3);
        assert!(b.is_quiet());
        assert!(loudness(&play(&mut b, 0.1)) < 0.001);
        for i in 0..100 {
            b.start(Arc::clone(&key), 1.0, 0.0, i);
        }
        assert!(play(&mut b, 0.2).iter().all(|v| v.abs() <= 1.0));
        assert!(b.voices.len() <= MOST_VOICES);
    }

    #[test]
    fn the_filter_takes_the_high_tones_and_the_room_stays_after_the_sound() {
        let hat = Arc::new(synth::pad(7, 0, 120.0));
        let mut b = Band::default();
        b.start(Arc::clone(&hat), 1.0, 0.0, 0);
        let open = loudness(&play(&mut b, 0.3));
        let mut b = Band {
            filter: 0.8,
            ..Default::default()
        };
        play(&mut b, 0.1);
        b.start(hat, 1.0, 0.0, 0);
        assert!(loudness(&play(&mut b, 0.3)) < open * 0.1);

        let clap = Arc::new(synth::pad(3, 0, 120.0));
        for (reverb, stays) in [(0.0, false), (0.6, true)] {
            let mut b = Band {
                reverb,
                ..Default::default()
            };
            b.start(Arc::clone(&clap), 1.0, 0.0, 0);
            play(&mut b, 0.5);
            let after = loudness(&play(&mut b, 0.3));
            assert_eq!(after > 0.002, stays, "{after}");
        }
    }
}

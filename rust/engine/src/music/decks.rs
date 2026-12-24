//! Two decks for songs of this computer: tempo, cue, loops, and beats that fall together.

use std::path::Path;
use std::sync::Arc;

use super::RATE;
use crate::media::decode::decode;

/// Longer songs would take too much memory.
const MOST_SECS: u32 = 15 * 60;

/// A song that is ready to play.
pub struct Track {
    /// Left and right in turn.
    pcm: Vec<i16>,
    pub bpm: f64,
    /// Where the first beat is, in frames.
    first: f64,
}

impl Track {
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut pcm: Vec<i16> = Vec::new();
        let rate = decode(path, MOST_SECS, |part, channels| {
            let two = |f: &[f32]| [f[0], *f.get(1).unwrap_or(&f[0])];
            pcm.extend(
                part.chunks_exact(channels)
                    .flat_map(two)
                    .map(|s| (s.clamp(-1.0, 1.0) * 32_767.0) as i16),
            );
        })?;
        if rate != RATE as u32 {
            pcm = at_our_speed(&pcm, f64::from(rate));
        }
        Ok(Self::new(pcm))
    }

    pub fn new(pcm: Vec<i16>) -> Self {
        let (bpm, first) = beats(&pcm);
        Self { pcm, bpm, first }
    }

    fn frames(&self) -> f64 {
        (self.pcm.len() / 2) as f64
    }

    pub fn secs(&self) -> f64 {
        self.frames() / f64::from(RATE)
    }

    /// Frames between two beats.
    fn beat(&self) -> f64 {
        60.0 / self.bpm * f64::from(RATE)
    }

    fn at(&self, i: isize) -> [f32; 2] {
        let i = i.clamp(0, (self.pcm.len() / 2) as isize - 1) as usize * 2;
        [
            f32::from(self.pcm[i]) / 32_768.0,
            f32::from(self.pcm[i + 1]) / 32_768.0,
        ]
    }
}

/// To 48 kHz.
fn at_our_speed(pcm: &[i16], rate: f64) -> Vec<i16> {
    let (step, n) = (rate / f64::from(RATE), pcm.len() / 2);
    if n == 0 {
        return Vec::new();
    }
    (0..(n as f64 / step) as usize)
        .flat_map(|k| {
            let p = k as f64 * step;
            let (i, t) = (p as usize, (p.fract()) as f32);
            let j = (i + 1).min(n - 1);
            [0, 1].map(|c| {
                let (a, b) = (f32::from(pcm[i * 2 + c]), f32::from(pcm[j * 2 + c]));
                (a + (b - a) * t) as i16
            })
        })
        .collect()
}

const HOP: usize = 480;

/// How fast a song is and where its first beat is. Songs without a beat get 120.
fn beats(pcm: &[i16]) -> (f64, f64) {
    // How much louder it became in each hundredth of a second, the bass counted more.
    let mut low = 0.0f32;
    let mut before = [0.0f32; 2];
    let ups: Vec<f32> = pcm
        .chunks_exact(HOP * 2)
        .take(100 * 180)
        .map(|c| {
            let mut e = [0.0f32; 2];
            for f in c.chunks_exact(2) {
                let x = (f32::from(f[0]) + f32::from(f[1])) / 65_536.0;
                low += (x - low) * 0.02;
                e[0] += low * low;
                e[1] += x * x;
            }
            let e = e.map(|v| (1.0 + v * 40.0).ln());
            let up = (e[0] - before[0]).max(0.0) * 1.5 + (e[1] - before[1]).max(0.0);
            before = e;
            up
        })
        .collect();
    let mean = ups.iter().sum::<f32>() / ups.len().max(1) as f32;
    let ups: Vec<f32> = ups.iter().map(|u| u - mean).collect();
    if ups.len() < 400 {
        return (120.0, 0.0);
    }
    let same = |lag: usize| -> f32 {
        let s: f32 = ups[lag..].iter().zip(&ups).map(|(a, b)| a * b).sum();
        s / (ups.len() - lag) as f32
    };
    let zero = same(0);
    if zero <= 1e-6 {
        return (120.0, 0.0);
    }
    // One beat, and the beats after it, must fit. Most music is near 120.
    let mut best = (0.0f32, 120.0f64);
    for bpm in 60..=200 {
        let beat = 6_000.0 / f64::from(bpm);
        let near = |n: f64| {
            let l = (beat * n).round() as usize;
            (l.saturating_sub(1)..=l + 1)
                .filter(|l| *l < ups.len())
                .map(same)
                .fold(0.0f32, f32::max)
        };
        let fits = near(1.0) + near(2.0) * 0.7 + near(4.0) * 0.5;
        let off = (f64::from(bpm) / 120.0).log2();
        let s = fits * (-off * off * 0.9).exp() as f32;
        if s > best.0 {
            best = (s, f64::from(bpm));
        }
    }
    if best.0 < zero * 0.08 {
        return (120.0, 0.0);
    }
    // A comb over the whole song finds the exact tempo and the place of the beats.
    let comb = |bpm: f64, first: f64| -> f32 {
        let beat = 6_000.0 / bpm;
        let n = ((ups.len() as f64 - first) / beat) as usize;
        let hit = |k: usize| {
            let p = first + k as f64 * beat;
            let (i, t) = (p as usize, p.fract() as f32);
            ups.get(i).copied().unwrap_or(0.0) * (1.0 - t)
                + ups.get(i + 1).copied().unwrap_or(0.0) * t
        };
        (0..n).map(hit).sum::<f32>() / n.max(1) as f32
    };
    let mut top = (f32::MIN, best.1, 0.0f64);
    let mut try_all = |from: f64, step: f64, n: i32| {
        for k in -n..=n {
            let bpm = from + f64::from(k) * step;
            for first in 0..(6_000.0 / bpm) as usize {
                let s = comb(bpm, first as f64);
                if s > top.0 {
                    top = (s, bpm, first as f64);
                }
            }
        }
        top.1
    };
    let near = try_all(best.1, 0.1, 12);
    let bpm = try_all(near, 0.02, 5);
    let (_, _, first) = top;
    // Many songs are made at a whole number.
    let whole = bpm.round();
    let bpm = if (bpm - whole).abs() < 0.06 {
        whole
    } else {
        bpm
    };
    (bpm, first * HOP as f64)
}

/// The least and most speed.
const SLOW: f64 = 0.5;
const FAST: f64 = 2.0;

#[derive(Default)]
pub struct Deck {
    track: Option<Arc<Track>>,
    at: f64,
    /// 1 is as it was made.
    speed: f64,
    pub plays: bool,
    cue: f64,
    around: Option<(f64, f64)>,
    pub volume: f32,
    loud: f32,
}

impl Deck {
    pub fn new() -> Self {
        Self {
            speed: 1.0,
            volume: 1.0,
            ..Default::default()
        }
    }

    pub fn load(&mut self, t: Option<Arc<Track>>) {
        let (volume, old) = (self.volume, self.track.take());
        *self = Self::new();
        self.volume = volume;
        // The first beat is a good place to begin.
        self.cue = t.as_ref().map_or(0.0, |t| t.first);
        self.at = 0.0;
        self.track = t;
        // Giving back that much memory takes longer than a block of sound.
        if let Some(old) = old {
            std::thread::spawn(move || drop(old));
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.track.is_some()
    }

    pub fn play(&mut self, on: bool) {
        if let Some(t) = &self.track {
            if on && self.at >= t.frames() - 1.0 {
                self.at = 0.0;
            }
            self.plays = on;
        }
    }

    /// Standing still, it marks this place. Playing, it goes back there and stops.
    pub fn cue(&mut self) {
        if self.plays {
            self.plays = false;
            self.at = self.cue;
        } else {
            self.cue = self.at;
        }
    }

    pub fn seek(&mut self, part: f64) {
        if let Some(t) = &self.track {
            self.at = t.frames() * part.clamp(0.0, 1.0);
            self.around = None;
        }
    }

    pub fn set_speed(&mut self, s: f64) {
        self.speed = s.clamp(SLOW, FAST);
    }

    /// A push with the finger, in seconds.
    pub fn nudge(&mut self, secs: f64) {
        if let Some(t) = &self.track {
            self.at = (self.at + secs * f64::from(RATE)).clamp(0.0, t.frames());
        }
    }

    /// Goes round and round for that many beats, from the beat that was last. Zero ends it.
    pub fn go_round(&mut self, beats: f64) {
        let Some(t) = &self.track else { return };
        if beats <= 0.0 {
            self.around = None;
            return;
        }
        let from = match self.around {
            Some((from, _)) => from,
            None => (t.first + ((self.at - t.first) / t.beat()).floor() * t.beat()).max(0.0),
        };
        self.around = Some((from, (from + beats * t.beat()).min(t.frames())));
    }

    /// The tempo that is heard.
    pub fn bpm(&self) -> Option<f64> {
        self.track.as_ref().map(|t| t.bpm * self.speed)
    }

    /// How far it is in the beat, from 0 to 1.
    fn phase(&self) -> f64 {
        let Some(t) = &self.track else { return 0.0 };
        ((self.at - t.first) / t.beat()).rem_euclid(1.0)
    }

    /// Takes the tempo of the other deck and lets the beats fall together.
    pub fn sync(&mut self, other: &Self) {
        let (Some(t), Some(want)) = (&self.track, other.bpm()) else {
            return;
        };
        let mut speed = want / t.bpm;
        // 70 and 140 are the same beat.
        while speed > 1.42 {
            speed /= 2.0;
        }
        while speed < 0.71 {
            speed *= 2.0;
        }
        let mut off = other.phase() - self.phase();
        off -= off.round();
        self.at = (self.at + off * t.beat()).clamp(0.0, t.frames());
        self.speed = speed;
    }

    /// Adds its sound to `out`.
    pub fn mix(&mut self, out: &mut [f32], fade: f32) {
        let Some(t) = &self.track else { return };
        for f in out.chunks_exact_mut(2) {
            // Starting and stopping takes a few milliseconds, so that nothing clicks.
            let want = if self.plays { fade * self.volume } else { 0.0 };
            self.loud += (want - self.loud) * 0.006;
            if !self.plays && self.loud < 1e-4 {
                self.loud = 0.0;
                return;
            }
            let i = self.at as isize;
            let by = (self.at - i as f64) as f32;
            let (a, b, c, d) = (t.at(i - 1), t.at(i), t.at(i + 1), t.at(i + 2));
            for n in 0..2 {
                let (a, b, c, d) = (a[n], b[n], c[n], d[n]);
                let v = b + 0.5
                    * by
                    * (c - a
                        + by * (2.0 * a - 5.0 * b + 4.0 * c - d + by * (3.0 * (b - c) + d - a)));
                f[n] += v * self.loud;
            }
            if self.plays {
                self.at += self.speed;
                if let Some((from, to)) = self.around {
                    if self.at >= to && to > from {
                        self.at -= to - from;
                    }
                }
                if self.at >= t.frames() - 1.0 {
                    self.plays = false;
                }
            }
        }
    }

    pub fn show(&self) -> serde_json::Value {
        let t = self.track.as_ref();
        let around = t.zip(self.around).map(|(t, (a, b))| (b - a) / t.beat());
        let part = |v: f64| t.map_or(0.0, |t| v / t.frames().max(1.0));
        serde_json::json!({
            "plays": self.plays,
            "secs": t.map(|t| t.secs()),
            "at": part(self.at),
            "cue": part(self.cue),
            "speed": self.speed,
            "bpm": self.bpm().map(|b| (b * 10.0).round() / 10.0),
            "round": around.map(|n| (n * 100.0).round() / 100.0),
            "beat": (self.phase() * 100.0).round() / 100.0,
            "volume": self.volume,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::music::synth;

    /// A song: a kick on every beat, a hat between them, and a quiet chord.
    pub fn song(bpm: f64, start: f64, secs: f64) -> Vec<i16> {
        let (kick, hat) = (synth::pad(0, 0, 120.0), synth::pad(2, 0, 120.0));
        let n = (secs * f64::from(RATE)) as usize;
        let mut mono: Vec<f32> = (0..n)
            .map(|i| (i as f32 * 220.0 / RATE * std::f32::consts::TAU).sin() * 0.05)
            .collect();
        let half = 30.0 / bpm * f64::from(RATE);
        for k in 0.. {
            let at = (start * f64::from(RATE) + k as f64 * half) as usize;
            if at >= n {
                break;
            }
            let s = if k % 2 == 0 { &kick } else { &hat };
            for (o, v) in mono[at..].iter_mut().zip(s) {
                *o += v * 0.5;
            }
        }
        mono.iter()
            .flat_map(|v| [(v * 32_000.0) as i16; 2])
            .collect()
    }

    #[test]
    fn the_tempo_and_the_beats_are_found() {
        for (bpm, start) in [(128.0, 0.31), (92.0, 0.1), (174.0, 0.2), (103.4, 0.5)] {
            let t = Track::new(song(bpm, start, 40.0));
            // Twice as slow is the same beat, and `sync` knows that.
            let half = (t.bpm * 2.0 - bpm).abs() < 0.12;
            assert!(half || (t.bpm - bpm).abs() < 0.06, "{} for {bpm}", t.bpm);
            let beat = 60.0 / bpm;
            let off = (t.first / f64::from(RATE) - start) / beat;
            assert!((off - off.round()).abs() * beat < 0.02, "{off} for {bpm}");
        }
        assert_eq!(Track::new(vec![0; 48_000 * 20]).bpm, 120.0);
        assert_eq!(Track::new(Vec::new()).bpm, 120.0);
    }

    #[test]
    fn two_songs_fall_on_one_beat() {
        let (mut a, mut b) = (Deck::new(), Deck::new());
        a.load(Some(Arc::new(Track::new(song(120.0, 0.0, 30.0)))));
        b.load(Some(Arc::new(Track::new(song(126.0, 0.17, 30.0)))));
        let mut out = vec![0.0; 9_600];
        a.play(true);
        a.mix(&mut out, 1.0);
        b.seek(0.2);
        b.sync(&a);
        b.play(true);
        assert!((b.bpm().unwrap() - 120.0).abs() < 0.1);
        for _ in 0..100 {
            a.mix(&mut out, 1.0);
            b.mix(&mut out, 1.0);
        }
        let off = a.phase() - b.phase();
        assert!((off - off.round()).abs() < 0.03, "{off}");
        // Half as fast is the same beat.
        b.load(Some(Arc::new(Track::new(song(62.0, 0.0, 30.0)))));
        b.sync(&a);
        let bpm = b.bpm().unwrap();
        assert!(
            (bpm - 60.0).abs() < 0.5 || (bpm - 120.0).abs() < 0.5,
            "{bpm}"
        );
    }

    #[test]
    fn a_loop_goes_round_and_cue_goes_back() {
        let mut d = Deck::new();
        d.load(Some(Arc::new(Track::new(song(120.0, 0.0, 20.0)))));
        d.seek(0.25);
        d.cue();
        d.play(true);
        d.go_round(4.0);
        let mut out = vec![0.0; 48_000 * 2];
        // Five seconds, but the loop is two seconds long.
        for _ in 0..5 {
            d.mix(&mut out, 1.0);
        }
        let secs = d.at / f64::from(RATE);
        assert!((4.9..=7.1).contains(&secs), "{secs}");
        d.go_round(0.0);
        for _ in 0..3 {
            d.mix(&mut out, 1.0);
        }
        assert!(d.at / f64::from(RATE) > 7.5);
        d.cue();
        assert!(!d.plays);
        assert!((d.at / f64::from(RATE) - 5.0).abs() < 0.01);
        // At the end it stops by itself.
        d.seek(0.99);
        d.play(true);
        d.mix(&mut out, 1.0);
        assert!(!d.plays);
    }
}

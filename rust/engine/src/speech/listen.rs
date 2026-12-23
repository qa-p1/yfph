//! Cuts what is heard into sentences: it waits for a voice, shows what it understands while somebody
//! speaks, and is done when they pause.

use std::time::Instant;

use yfph_core::model::AppFailure;

use super::ear::{Ear, Words, RATE};

/// 20 ms.
const BLOCK: usize = RATE / 50;
const BEFORE: usize = 15;
/// How long a pause ends a sentence.
const PAUSE: usize = 32;
const LONGEST: usize = RATE * 24;

#[derive(Debug, Clone, PartialEq)]
pub struct Heard {
    pub words: Words,
    /// It will not change any more.
    pub done: bool,
    /// The sound of it, for what is translated from it.
    pub pcm: Vec<f32>,
}

pub struct Listener {
    rest: Vec<f32>,
    /// What came just before somebody spoke.
    before: std::collections::VecDeque<Vec<f32>>,
    said: Vec<f32>,
    floor: f32,
    loud: usize,
    quiet: usize,
    speaking: bool,
    /// How much of `said` was heard the last time.
    heard: usize,
    voiced: usize,
    /// The language of this sentence. To find it takes as long as to understand it.
    lang: Option<String>,
    /// How long it took the last time, in samples.
    took: usize,
}

impl Default for Listener {
    fn default() -> Self {
        Self {
            rest: Vec::new(),
            before: Default::default(),
            said: Vec::new(),
            floor: 0.004,
            loud: 0,
            quiet: 0,
            speaking: false,
            heard: 0,
            voiced: 0,
            lang: None,
            took: 0,
        }
    }
}

impl Listener {
    pub fn speaking(&self) -> bool {
        self.speaking
    }

    /// Takes sound of 16 kHz. `more`: there is more waiting, so nothing is shown in between.
    pub fn feed(
        &mut self,
        pcm: &[f32],
        ear: &mut dyn Ear,
        lang: Option<&str>,
        more: bool,
    ) -> Result<Vec<Heard>, AppFailure> {
        self.rest.extend(pcm);
        let mut out = Vec::new();
        let whole = self.rest.len() / BLOCK * BLOCK;
        let all: Vec<f32> = self.rest.drain(..whole).collect();
        for b in all.chunks_exact(BLOCK) {
            if self.block(b) {
                out.extend(self.end(ear, lang)?);
            }
        }
        // About every second, and so that the computer rests as long as it thinks.
        let new = self.said.len() - self.heard;
        if self.speaking && !more && new > RATE.max(self.took * 2) && self.voiced > 20 {
            self.heard = self.said.len();
            let from = Instant::now();
            let words = ear.hear(&self.said, lang.or(self.lang.as_deref()), false)?;
            self.took = (from.elapsed().as_secs_f32() * RATE as f32) as usize;
            if self.said.len() > RATE * 5 / 2 && self.lang.is_none() {
                self.lang = Some(words.lang.clone());
            }
            if !words.text.is_empty() {
                out.push(Heard {
                    words,
                    done: false,
                    pcm: Vec::new(),
                });
            }
        }
        Ok(out)
    }

    /// Ends what is being said right now.
    pub fn end(
        &mut self,
        ear: &mut dyn Ear,
        lang: Option<&str>,
    ) -> Result<Option<Heard>, AppFailure> {
        let pcm = std::mem::take(&mut self.said);
        let (real, found) = (self.voiced >= 8, self.lang.take());
        (
            self.speaking,
            self.heard,
            self.quiet,
            self.loud,
            self.voiced,
        ) = (false, 0, 0, 0, 0);
        if !real {
            return Ok(None);
        }
        let words = ear.hear(&pcm, lang.or(found.as_deref()), false)?;
        Ok((!words.text.is_empty()).then_some(Heard {
            words,
            done: true,
            pcm,
        }))
    }

    /// True when the sentence is over.
    fn block(&mut self, b: &[f32]) -> bool {
        let level = (b.iter().map(|x| x * x).sum::<f32>() / b.len() as f32).sqrt();
        let voice = level > (self.floor * 3.0).max(0.0025);
        // How quiet the room is: it falls at once and rises slowly.
        self.floor = if level < self.floor {
            self.floor * 0.8 + level * 0.2
        } else {
            (self.floor * if self.speaking { 1.0005 } else { 1.01 })
                .min(level)
                .min(0.05)
        }
        .max(0.0002);
        if !self.speaking {
            self.loud = if voice { self.loud + 1 } else { 0 };
            self.before.push_back(b.to_vec());
            if self.before.len() > BEFORE {
                self.before.pop_front();
            }
            if self.loud >= 3 {
                self.speaking = true;
                self.said = self.before.drain(..).flatten().collect();
                self.voiced = self.loud;
                self.quiet = 0;
            }
            return false;
        }
        self.said.extend(b);
        if voice {
            self.quiet = 0;
            self.voiced += 1;
        } else {
            self.quiet += 1;
        }
        // Somebody who never pauses is cut at a short gap, and at last anywhere.
        let gap = self.said.len() > LONGEST / 2 && self.quiet >= 8;
        self.quiet >= PAUSE || gap || self.said.len() >= LONGEST
    }
}

/// From 48 kHz to 16 kHz, without tones that would come back wrong.
pub struct Down {
    last: Vec<f32>,
    taps: Vec<f32>,
}

impl Default for Down {
    fn default() -> Self {
        const N: usize = 48;
        let mut taps: Vec<f32> = (0..=N)
            .map(|i| {
                let x = i as f32 - N as f32 / 2.0;
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos();
                let c = 2.0 * 7_200.0 / 48_000.0;
                let s = std::f32::consts::PI * x;
                w * if x == 0.0 { c } else { (s * c).sin() / s }
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Self {
            last: vec![0.0; N],
            taps,
        }
    }
}

impl Down {
    pub fn run(&mut self, pcm: &[f32]) -> Vec<f32> {
        self.last.extend(pcm);
        let n = self.taps.len();
        let mut out = Vec::with_capacity(pcm.len() / 3 + 1);
        let mut at = 0;
        while at + n <= self.last.len() {
            let part = &self.last[at..at + n];
            out.push(part.iter().zip(&self.taps).map(|(a, b)| a * b).sum());
            at += 3;
        }
        self.last.drain(..at.min(self.last.len()));
        out
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Says how long the sound was that it got.
    pub struct Counts(pub Vec<f32>);
    impl Ear for Counts {
        fn hear(&mut self, pcm: &[f32], _: Option<&str>, _: bool) -> Result<Words, AppFailure> {
            self.0.push(pcm.len() as f32 / RATE as f32);
            Ok(Words {
                text: format!("{} words.", self.0.len()),
                lang: "en".into(),
            })
        }
    }

    pub fn voice(secs: f32, loud: f32) -> Vec<f32> {
        (0..(secs * RATE as f32) as usize)
            .map(|i| {
                (i as f32 * 0.09).sin() * loud + ((i * 7_919 % 101) as f32 / 101.0 - 0.5) * 0.002
            })
            .collect()
    }

    #[test]
    fn a_pause_ends_a_sentence_and_silence_is_never_heard() {
        let (mut l, mut ear) = (Listener::default(), Counts(vec![]));
        let mut sound = voice(2.0, 0.0);
        sound.extend(voice(2.6, 0.2));
        sound.extend(voice(0.3, 0.0));
        sound.extend(voice(0.8, 0.2));
        sound.extend(voice(1.5, 0.0));
        sound.extend(voice(0.04, 0.3)); // a click
        sound.extend(voice(2.0, 0.0));
        let mut out = Vec::new();
        for c in sound.chunks(1_700) {
            out.extend(l.feed(c, &mut ear, None, false).unwrap());
        }
        let done: Vec<_> = out.iter().filter(|h| h.done).collect();
        assert_eq!(done.len(), 1, "{:?}", ear.0);
        let long = done[0].pcm.len() as f32 / RATE as f32;
        assert!((4.2..5.0).contains(&long), "{long}");
        assert!(out.iter().filter(|h| !h.done).count() >= 2);
        assert!(!l.speaking());
    }

    #[test]
    fn one_who_never_pauses_is_cut() {
        let (mut l, mut ear) = (Listener::default(), Counts(vec![]));
        let mut n = 0;
        for c in voice(60.0, 0.2).chunks(8_000) {
            n += l.feed(c, &mut ear, None, true).unwrap().len();
        }
        assert_eq!(n, 2);
        assert!(l.end(&mut ear, None).unwrap().is_some());
        assert!(ear.0.iter().all(|s| *s < 25.0));
    }

    #[test]
    fn high_tones_are_gone_and_low_ones_stay() {
        let run = |hz: f32| {
            let s: Vec<f32> = (0..48_000)
                .map(|i| (i as f32 / 48_000.0 * hz * std::f32::consts::TAU).sin())
                .collect();
            let mut d = Down::default();
            let out: Vec<f32> = s.chunks(959).flat_map(|c| d.run(c)).collect();
            assert!((15_990..=16_000).contains(&out.len()), "{}", out.len());
            (out[200..].iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt()
        };
        assert!((run(1_000.0) - 0.707).abs() < 0.02);
        assert!(run(11_000.0) < 0.01);
    }
}

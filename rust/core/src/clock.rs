//! The clock of another device, and playing sound by it.
//!
//! Clocks of two devices tell different times and one is a little faster. Every ping shows both: the
//! quicker the answer came, the less it can be wrong.

use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::Instant;

/// How many answers are remembered, and how many of the quickest count.
const KEEP: usize = 48;
const BEST: usize = 6;

/// Milliseconds on the clock of this process.
pub fn now_ms() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1_000.0
}

#[derive(Debug, Default)]
pub struct Clock {
    /// How long the answer took, and how far the other clock is ahead.
    seen: VecDeque<(f64, f64)>,
}

impl Clock {
    /// A question went out at `sent`, was answered at `there` on the other clock, and the answer came at
    /// `back`.
    pub fn hear(&mut self, sent: f64, there: f64, back: f64) {
        let trip = back - sent;
        let ahead = there - (sent + back) / 2.0;
        if !(0.0..5_000.0).contains(&trip) || !ahead.is_finite() {
            return;
        }
        // The other side started again, and its clock too.
        if self
            .seen
            .back()
            .is_some_and(|(_, a)| (a - ahead).abs() > 1_000.0)
        {
            self.seen.clear();
        }
        self.seen.push_back((trip, ahead));
        if self.seen.len() > KEEP {
            self.seen.pop_front();
        }
    }

    pub fn is_ready(&self) -> bool {
        self.seen.len() >= 4
    }

    /// What to add to a time here to get the time there, in milliseconds.
    pub fn offset(&self) -> f64 {
        let mut all: Vec<(f64, f64)> = self.seen.iter().copied().collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.truncate(BEST);
        // One part of the way can be slower than the other: the quickest count most.
        let weight = |trip: f64| 1.0 / (trip - all.first().map_or(0.0, |a| a.0) + 0.2);
        let sum: f64 = all.iter().map(|(t, _)| weight(*t)).sum();
        if sum > 0.0 {
            all.iter().map(|(t, a)| a * weight(*t)).sum::<f64>() / sum
        } else {
            0.0
        }
    }
}

/// Says when each piece of a sound belongs, although the pieces come in jumps.
#[derive(Debug, Default)]
pub struct Stamps {
    next: Option<f64>,
}

impl Stamps {
    /// The time of the first of `frames` samples that ended about `now`.
    pub fn of(&mut self, frames: usize, now: f64) -> f64 {
        let long = frames as f64 / 48.0;
        let real = now - long;
        let at = match self.next {
            Some(n) if (n - real).abs() < 80.0 => n + (real - n) * 0.01,
            _ => real,
        };
        self.next = Some(at + long);
        at
    }
}

/// Plays a sound at the same moment as every other device that has it.
pub struct InTime {
    /// Left and right at 48 kHz. The first one belongs to `start`.
    parts: VecDeque<[f32; 2]>,
    start: f64,
    /// Which sample is next, between two of them too.
    at: f64,
    playing: bool,
    /// How far behind it is, in samples, without the trembling of the clocks.
    late: f64,
    offset: f64,
    /// How long everybody waits, for what comes late.
    pub wait_ms: f64,
}

impl Default for InTime {
    fn default() -> Self {
        Self {
            parts: VecDeque::new(),
            start: 0.0,
            at: 0.0,
            playing: false,
            late: 0.0,
            offset: 0.0,
            wait_ms: 150.0,
        }
    }
}

/// More than two seconds are never waiting.
const MOST: usize = 96_000;

impl InTime {
    /// A piece that belongs to `at` on the clock that is `offset` ahead.
    pub fn hear(&mut self, at: f64, stereo: &[f32], offset: f64) {
        self.offset = offset;
        let end = self.start + self.parts.len() as f64 / 48.0;
        let off = at - end;
        if self.parts.is_empty() || !(-50.0..1_000.0).contains(&off) {
            self.parts.clear();
            self.start = at;
            self.playing = false;
        } else if off > 5.0 {
            // Something got lost.
            let gap = (off * 48.0) as usize;
            self.parts.extend(std::iter::repeat_n([0.0; 2], gap));
        } else {
            // The times are exact to a fraction of a sample over many pieces.
            self.start += off * 0.05;
        }
        self.parts.extend(stereo.as_chunks::<2>().0);
        while self.parts.len() > MOST {
            self.drop_first(self.parts.len() - MOST);
        }
    }

    fn drop_first(&mut self, n: usize) {
        self.parts.drain(..n.min(self.parts.len()));
        self.start += n as f64 / 48.0;
        self.at -= n as f64;
    }

    /// Fills `out` (left and right in turn) with what is heard from `when` on, a time of this device's
    /// clock. `rate` is that of the speaker.
    pub fn fill(&mut self, out: &mut [f32], when: f64, rate: f64) {
        out.fill(0.0);
        if self.parts.is_empty() || rate < 8_000.0 {
            self.playing = false;
            return;
        }
        let want = (when + self.offset - self.wait_ms - self.start) * 48.0;
        let off = want - self.at;
        if !self.playing || off.abs() > 1_440.0 {
            (self.at, self.late, self.playing) = (want, 0.0, true);
        } else {
            self.late += (off - self.late) * 0.1;
        }
        // Nobody hears that it plays a third of a percent faster or slower.
        let step = 48_000.0 / rate * (1.0 + (self.late / 24_000.0).clamp(-0.003, 0.003));
        for o in out.as_chunks_mut::<2>().0 {
            let i = self.at.floor();
            let k = (self.at - i) as f32;
            if i >= 0.0 {
                let i = i as usize;
                if let (Some(a), Some(b)) = (self.parts.get(i), self.parts.get(i + 1)) {
                    *o = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k];
                }
            }
            self.at += step;
        }
        if self.at > 1.0 {
            let done = (self.at as usize - 1).min(self.parts.len());
            self.drop_first(done);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: &mut u32) -> f64 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(*seed >> 16) / 65_536.0
    }

    #[test]
    fn clocks_agree_through_a_busy_network() {
        let (mut c, mut s) = (Clock::default(), 3);
        for i in 0..50 {
            let sent = f64::from(i) * 200.0;
            // Both ways take from 2 to 32 milliseconds, mostly little.
            let (a, b) = (noise(&mut s).powi(4) * 30.0, noise(&mut s).powi(4) * 30.0);
            let there = sent + 2.0 + a + 5_000_000.25;
            c.hear(sent, there, sent + 4.0 + a + b);
        }
        assert!(c.is_ready());
        assert!(
            (c.offset() - 5_000_000.25).abs() < 1.0,
            "{}",
            c.offset() - 5_000_000.25
        );
        // The computer started again.
        for i in 0..6 {
            let sent = 20_000.0 + f64::from(i) * 200.0;
            c.hear(sent, sent + 1.0 + 77.0, sent + 2.0);
        }
        assert!((c.offset() - 77.0).abs() < 1.0);
    }

    /// A speaker that is a little too fast plays a click exactly when it belongs, also after a minute, and
    /// also when it came late.
    #[test]
    fn everybody_plays_a_click_at_the_same_moment() {
        for (rate, real, joins, offset) in [
            (48_000.0, 48_000.0, 0.0, 0.0),
            (48_000.0, 48_006.0, 0.0, 1_234.5),
            (44_100.0, 44_096.0, 20_000.0, -9_876.5),
        ] {
            let mut p = InTime::default();
            let mut seed = 11;
            let mut stamps = Stamps::default();
            // The computer: 10 ms pieces with a click every second, that arrive with a delay.
            let mut on_way: VecDeque<(f64, f64, Vec<f32>)> = VecDeque::new();
            let (mut made, mut played) = (0usize, 0.0f64);
            let mut clicks: Vec<f64> = Vec::new();
            for ms in 0..60_000 {
                let now = f64::from(ms);
                if ms % 10 == 0 {
                    let mut b = vec![0.0f32; 960];
                    if made % 48_000 == 0 {
                        b[0] = 1.0;
                        b[1] = 1.0;
                    }
                    made += 480;
                    let at = stamps.of(480, now + 10.0 + noise(&mut seed) * 6.0);
                    on_way.push_back((now + 20.0 + noise(&mut seed) * 60.0, at, b));
                }
                if on_way.front().is_some_and(|f| f.0 <= now) && now >= joins {
                    if let Some((_, at, b)) = on_way.pop_front() {
                        p.hear(at, &b, offset);
                    }
                }
                // The speaker asks for 10 ms when it played as much.
                if now >= joins && (now - joins) * real / 1_000.0 >= played {
                    let mut out = vec![0.0f32; (rate / 100.0) as usize * 2];
                    let when = joins + played / real * 1_000.0;
                    let told = when - offset + noise(&mut seed) - 0.5;
                    p.fill(&mut out, told, rate);
                    for (i, o) in out.chunks(2).enumerate() {
                        if o[0] > 0.4 {
                            clicks.push(when + i as f64 / real * 1_000.0);
                        }
                    }
                    played += rate / 100.0;
                }
            }
            let last = &clicks[clicks.len() - 8..];
            for c in last {
                // A click belongs to a whole second, and everybody waits 150 ms. The pieces were 3 ms late on
                // average before they were stamped.
                let off = (c - 153.0).rem_euclid(1_000.0);
                let off = if off > 500.0 { off - 1_000.0 } else { off };
                assert!(off.abs() < 1.0, "{rate} {real} {off}");
            }
            assert!(clicks.len() as f64 > (60_000.0 - joins) / 1_000.0 - 3.0);
        }
    }
}

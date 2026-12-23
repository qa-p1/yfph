//! Keeps what was played and writes it as a `.mid` file, which every music program opens.

use std::time::{Duration, Instant};

/// Ticks for one beat.
const BEAT: u32 = 480;

pub struct Take {
    from: Instant,
    tempo: f32,
    notes: Vec<(Duration, [u8; 3])>,
    /// What is held: channel and note.
    on: Vec<(u8, u8)>,
}

fn long(mut n: u32, to: &mut Vec<u8>) {
    let mut part = vec![(n & 0x7f) as u8];
    while n > 0x7f {
        n >>= 7;
        part.push((n & 0x7f) as u8 | 0x80);
    }
    to.extend(part.iter().rev());
}

impl Take {
    pub fn new(tempo: f32) -> Self {
        Self {
            from: Instant::now(),
            tempo: tempo.clamp(20.0, 400.0),
            notes: Vec::new(),
            on: Vec::new(),
        }
    }

    pub fn secs(&self) -> u64 {
        self.from.elapsed().as_secs()
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    pub fn push(&mut self, msg: [u8; 3]) {
        self.push_at(self.from.elapsed(), msg);
    }

    /// Lets go what is still held, so that no note of the file goes on for ever.
    pub fn end(&mut self) {
        for (c, n) in std::mem::take(&mut self.on) {
            self.notes.push((self.from.elapsed(), [0x80 | c, n, 0]));
        }
    }

    fn push_at(&mut self, at: Duration, msg: [u8; 3]) {
        let key = (msg[0] & 0x0f, msg[1]);
        if msg[0] & 0xf0 == 0x90 {
            self.on.push(key);
        } else if let Some(i) = self.on.iter().position(|k| *k == key) {
            self.on.swap_remove(i);
        } else {
            // It began before the recording.
            return;
        }
        self.notes.push((at, msg));
    }

    /// The whole file. Silence before the first note is left out.
    pub fn file(&self) -> Vec<u8> {
        let mut track = vec![0, 0xff, 0x51, 0x03];
        let beat = (60_000_000.0 / self.tempo) as u32;
        track.extend(&beat.to_be_bytes()[1..]);
        let first = self.notes.first().map(|n| n.0).unwrap_or_default();
        let mut last = 0u32;
        for (at, msg) in &self.notes {
            let secs = at.saturating_sub(first).as_secs_f64();
            let tick = (secs * f64::from(self.tempo) / 60.0 * f64::from(BEAT)).round() as u32;
            long(tick.saturating_sub(last), &mut track);
            last = last.max(tick);
            track.extend(msg);
        }
        track.extend([0, 0xff, 0x2f, 0]);
        let mut out = b"MThd\0\0\0\x06\0\0\0\x01".to_vec();
        out.extend((BEAT as u16).to_be_bytes());
        out.extend(b"MTrk");
        out.extend((track.len() as u32).to_be_bytes());
        out.extend(track);
        out
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Reads a file back: the tempo, and each note with its time in seconds.
    pub fn read(file: &[u8]) -> (f64, Vec<(f64, [u8; 3])>) {
        assert_eq!(&file[..14], b"MThd\0\0\0\x06\0\0\0\x01\x01\xe0");
        assert_eq!(&file[14..18], b"MTrk");
        let size = u32::from_be_bytes(file[18..22].try_into().unwrap()) as usize;
        let mut t = &file[22..];
        assert_eq!(t.len(), size);
        let (mut tempo, mut now, mut out) = (120.0, 0u32, Vec::new());
        loop {
            let mut n = 0u32;
            loop {
                let b = t[0];
                t = &t[1..];
                n = n << 7 | u32::from(b & 0x7f);
                if b < 0x80 {
                    break;
                }
            }
            now += n;
            if t[0] == 0xff {
                let (kind, len) = (t[1], t[2] as usize);
                if kind == 0x51 {
                    let us = u32::from_be_bytes([0, t[3], t[4], t[5]]);
                    tempo = 60_000_000.0 / f64::from(us);
                }
                t = &t[3 + len..];
                if kind == 0x2f {
                    assert!(t.is_empty());
                    return (tempo, out);
                }
                continue;
            }
            let secs = f64::from(now) / 480.0 * 60.0 / tempo;
            out.push((secs, t[..3].try_into().unwrap()));
            t = &t[3..];
        }
    }

    #[test]
    fn the_file_opens_with_the_same_notes() {
        let mut take = Take::new(93.0);
        let ms = Duration::from_millis;
        let played = [
            (ms(4_000), [0x90, 60, 100]),
            (ms(4_250), [0x99, 36, 127]),
            (ms(4_251), [0x89, 36, 0]),
            (ms(64_000), [0x80, 60, 0]),
        ];
        for (at, m) in played {
            take.push_at(at, m);
        }
        let (tempo, notes) = read(&take.file());
        assert!((tempo - 93.0).abs() < 0.01);
        assert_eq!(notes.len(), 4);
        for ((at, m), (secs, got)) in played.iter().zip(notes) {
            assert_eq!(*m, got);
            let want = at.as_secs_f64() - 4.0;
            assert!((secs - want).abs() < 0.003, "{secs} {want}");
        }
        assert!(read(&Take::new(120.0).file()).1.is_empty());
    }
}

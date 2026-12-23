//! A screen as a stream that TVs understand: H.264 and AAC in an MPEG transport stream, as one long
//! file or cut into parts of a second.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use rusty_aac::{AacEncoder, AacEncoderConfig};

use crate::media::codec::{VideoContent, VideoEncoder};
use crate::media::frame::Frame;
use crate::media::framing::{fit_i420, Size};
use crate::media::loopback::Loopback;

const FPS: u32 = 30;
/// Parts that are kept for a TV that fetches them.
const KEPT: usize = 8;

type Bytes = Arc<Vec<u8>>;

#[derive(Default)]
struct Inner {
    newest: Option<Arc<Frame>>,
    /// The number, the seconds and the data of each part.
    parts: VecDeque<(u64, f32, Bytes)>,
    /// Who follows the long file. They begin with the next part.
    follow: Vec<(SyncSender<Bytes>, bool)>,
    sound: Vec<f32>,
}

struct Shared {
    inner: Mutex<Inner>,
    more: Condvar,
    stop: AtomicBool,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Live {
    shared: Arc<Shared>,
}

impl Live {
    /// `sound` is read for as long as the stream runs.
    pub fn start(size: (u32, u32), sound: Option<Box<dyn Loopback>>) -> Arc<Self> {
        let shared = Arc::new(Shared {
            inner: Mutex::default(),
            more: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let has_sound = sound.is_some();
        if let Some(mut from) = sound {
            let s = Arc::clone(&shared);
            std::thread::spawn(move || {
                let mut block = vec![0.0; 960];
                while !s.stop.load(Ordering::Relaxed) && !from.ended() {
                    let n = from.read_stereo_48k(&mut block);
                    let mut g = s.lock();
                    g.sound.extend(&block[..n]);
                    // More than a second behind is of no use.
                    let too_much = g.sound.len().saturating_sub(96_000);
                    g.sound.drain(..too_much);
                    drop(g);
                    if n == 0 {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            });
        }
        let s = Arc::clone(&shared);
        std::thread::spawn(move || make(&s, size, has_sound));
        Arc::new(Self { shared })
    }

    /// Hands over pictures without keeping the stream on.
    pub fn sink(&self) -> impl Fn(Arc<Frame>) + Send + Sync + 'static {
        let to = Arc::downgrade(&self.shared);
        move |f| {
            if let Some(s) = to.upgrade() {
                s.lock().newest = Some(f);
            }
        }
    }

    /// The list of parts. Waits until there are enough to begin.
    pub fn list(&self) -> String {
        let g = self.shared.lock();
        let few = |g: &mut Inner| g.parts.len() < 3;
        let (g, _) = self
            .shared
            .more
            .wait_timeout_while(g, Duration::from_secs(8), few)
            .unwrap_or_else(|e| e.into_inner());
        let first = g.parts.front().map_or(0, |p| p.0);
        let mut out = format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:{first}\n"
        );
        for (n, secs, _) in &g.parts {
            out.push_str(&format!("#EXTINF:{secs:.3},\n{n}.ts\n"));
        }
        out
    }

    pub fn part(&self, n: u64) -> Option<Bytes> {
        let g = self.shared.lock();
        g.parts.iter().find(|p| p.0 == n).map(|p| Arc::clone(&p.2))
    }

    /// The stream from the next full picture on.
    pub fn follow(&self) -> Receiver<Bytes> {
        let (tx, rx) = sync_channel(200);
        self.shared.lock().follow.push((tx, false));
        rx
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

fn make(s: &Shared, size: (u32, u32), has_sound: bool) {
    let size = Size {
        width: size.0,
        height: size.1,
    };
    let bits = if size.width > 1_280 {
        9_000_000
    } else {
        5_000_000
    };
    let mut video = match VideoEncoder::new(VideoContent::Screen, bits, FPS) {
        Ok(v) => v,
        Err(e) => {
            log::warn!("tv: {e}");
            return;
        }
    };
    let mut voice = has_sound.then(|| {
        let mut e = AacEncoder::new(AacEncoderConfig {
            bitrate_bps: 128_000,
            ..Default::default()
        });
        e.set_streaming(true);
        e
    });
    let mut mux = Mux::new(has_sound);
    let from = Instant::now();
    let (mut n, mut part, mut began) = (0u64, Vec::new(), Duration::ZERO);
    let mut tick = 0u32;
    // Sound that was encoded, in samples, from the moment it began.
    let (mut heard, mut first_sound) = (0u64, None);
    let mut upright: Option<(u64, Arc<Frame>)> = None;
    while !s.stop.load(Ordering::Relaxed) {
        let due = Duration::from_secs_f64(f64::from(tick) / f64::from(FPS));
        if let Some(rest) = due.checked_sub(from.elapsed()) {
            std::thread::sleep(rest);
        } else if from.elapsed() > due + Duration::from_secs(1) {
            // Too slow, or the computer slept.
            tick = (from.elapsed().as_secs_f64() * f64::from(FPS)) as u32;
        }
        tick += 1;
        let now = from.elapsed();
        let (frame, pcm) = {
            let mut g = s.lock();
            (g.newest.clone(), std::mem::take(&mut g.sound))
        };
        let Some(frame) = frame else { continue };
        let fits = (frame.width, frame.height) == (size.width, size.height);
        let shown = match &upright {
            Some((seq, f)) if *seq == frame.seq => Arc::clone(f),
            _ if fits => frame,
            _ => {
                let f = Arc::new(boxed(&frame, size));
                upright = Some((frame.seq, Arc::clone(&f)));
                f
            }
        };
        let cut = part.is_empty() || now.saturating_sub(began) >= Duration::from_secs(1);
        let mut fresh = Vec::new();
        if let Some(e) = &mut voice {
            if !pcm.is_empty() {
                let behind = Duration::from_secs_f64(pcm.len() as f64 / 96_000.0);
                let at = *first_sound.get_or_insert(now.saturating_sub(behind));
                let _ = e.push_pcm(&pcm, 2, 48_000);
                while let Ok(p) = e.next_packet() {
                    let when = at + Duration::from_secs_f64(heard as f64 / 48_000.0);
                    heard += 1_024;
                    mux.sound(&p.data, when, &mut fresh);
                }
            }
        }
        let picture = match video.encode(&shown, cut, now) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("tv: {e}");
                return;
            }
        };
        let key = picture.as_ref().is_some_and(|p| p.key);
        if key && cut {
            if !part.is_empty() {
                let secs = now.saturating_sub(began).as_secs_f32();
                let mut g = s.lock();
                g.parts
                    .push_back((n, secs, Arc::new(std::mem::take(&mut part))));
                if g.parts.len() > KEPT {
                    g.parts.pop_front();
                }
                drop(g);
                s.more.notify_all();
                n += 1;
            }
            began = now;
            let mut head = Vec::new();
            mux.tables(&mut head);
            if let Some(p) = &picture {
                mux.video(&p.data, now, true, &mut head);
            }
            head.append(&mut fresh);
            fresh = head;
        } else if let Some(p) = &picture {
            mux.video(&p.data, now, key, &mut fresh);
        } else {
            mux.clock(now, &mut fresh);
        }
        if part.is_empty() && !key {
            continue;
        }
        part.extend(&fresh);
        let fresh = Arc::new(fresh);
        s.lock().follow.retain_mut(|(to, on)| {
            *on |= key && cut;
            !*on || !matches!(
                to.try_send(Arc::clone(&fresh)),
                Err(TrySendError::Disconnected(_) | TrySendError::Full(_))
            )
        });
    }
}

/// The whole picture in the middle, with black beside it.
fn boxed(f: &Frame, size: Size) -> Frame {
    let by = (size.width as f32 / f.width as f32).min(size.height as f32 / f.height as f32);
    let even = |n: f32, most: u32| (n.round() as u32 & !1).clamp(16, most);
    let inner = Size {
        width: even(f.width as f32 * by, size.width),
        height: even(f.height as f32 * by, size.height),
    };
    let small = fit_i420(f, 0, inner, None);
    if (inner.width, inner.height) == (size.width, size.height) {
        return small;
    }
    let mut out = Frame::new_blank(size.width, size.height, f.seq);
    out.y.fill(16);
    out.u.fill(128);
    out.v.fill(128);
    let (left, top) = (
        (size.width - inner.width) / 4 * 2,
        (size.height - inner.height) / 4 * 2,
    );
    for (from, to, half) in [
        (&small.y, &mut out.y, 1usize),
        (&small.u, &mut out.u, 2),
        (&small.v, &mut out.v, 2),
    ] {
        let (w, wide) = (inner.width as usize / half, size.width as usize / half);
        let start = top as usize / half * wide + left as usize / half;
        for (row, line) in from.chunks_exact(w).enumerate() {
            let at = start + row * wide;
            if let Some(o) = to.get_mut(at..at + w) {
                o.copy_from_slice(line);
            }
        }
    }
    out
}

const TABLE: u16 = 0x1000;
const VIDEO: u16 = 0x100;
const SOUND: u16 = 0x101;

/// Cuts everything into the packets of 188 bytes that TV stations send.
struct Mux {
    count: [u8; 4],
    sound: bool,
}

fn crc(data: &[u8]) -> u32 {
    data.iter().fold(u32::MAX, |mut c, b| {
        c ^= u32::from(*b) << 24;
        for _ in 0..8 {
            c = c << 1 ^ if c >> 31 == 1 { 0x04c1_1db7 } else { 0 };
        }
        c
    })
}

/// Everything is a bit later than it happened, so that no time is before zero.
fn ticks(at: Duration) -> u64 {
    (at.as_micros() as u64 * 9 / 100 + 63_000) & 0x1_ffff_ffff
}

fn stamp(t: u64) -> [u8; 5] {
    [
        0x21 | (t >> 29) as u8 & 0x0e,
        (t >> 22) as u8,
        0x01 | (t >> 14) as u8 & 0xfe,
        (t >> 7) as u8,
        0x01 | (t << 1) as u8,
    ]
}

impl Mux {
    fn new(sound: bool) -> Self {
        Self {
            count: [0; 4],
            sound,
        }
    }

    fn slot(pid: u16) -> usize {
        match pid {
            0 => 0,
            TABLE => 1,
            VIDEO => 2,
            _ => 3,
        }
    }

    fn section(&mut self, pid: u16, body: &[u8], out: &mut Vec<u8>) {
        let mut all = vec![0];
        all.extend(body);
        all.extend(crc(body).to_be_bytes());
        all.resize(184, 0xff);
        self.packet(pid, true, None, false, &mut all.as_slice(), out);
    }

    /// Which streams there are. Stands at the start of every part.
    fn tables(&mut self, out: &mut Vec<u8>) {
        let [a, b] = (0xe000 | TABLE).to_be_bytes();
        self.section(0, &[0, 0xb0, 13, 0, 1, 0xc1, 0, 0, 0, 1, a, b], out);
        let pid = |p: u16| (0xe000 | p).to_be_bytes();
        let [a, b] = pid(VIDEO);
        let mut m = vec![
            2, 0xb0, 0, 0, 1, 0xc1, 0, 0, a, b, 0xf0, 0, 0x1b, a, b, 0xf0, 0,
        ];
        if self.sound {
            let [a, b] = pid(SOUND);
            m.extend([0x0f, a, b, 0xf0, 0]);
        }
        m[2] = (m.len() - 3 + 4) as u8;
        self.section(TABLE, &m, out);
    }

    /// Takes as much from `data` as fits into one packet.
    fn packet(
        &mut self,
        pid: u16,
        first: bool,
        clock: Option<u64>,
        key: bool,
        data: &mut &[u8],
        out: &mut Vec<u8>,
    ) {
        let c = &mut self.count[Self::slot(pid)];
        let [a, b] = (pid | if first { 0x4000 } else { 0 }).to_be_bytes();
        // What stands before the data: the clock, and filling when the data is short.
        let mut extra: Vec<u8> = Vec::new();
        if clock.is_some() || key {
            extra.push(if clock.is_some() { 0x10 } else { 0 } | if key { 0x40 } else { 0 });
        }
        if let Some(t) = clock {
            extra.extend([
                (t >> 25) as u8,
                (t >> 17) as u8,
                (t >> 9) as u8,
                (t >> 1) as u8,
                (t << 7) as u8 | 0x7e,
                0,
            ]);
        }
        let room = 184 - if extra.is_empty() { 0 } else { extra.len() + 1 };
        let mut length_only = false;
        if data.len() < room {
            let missing = room - data.len();
            if extra.is_empty() {
                // One byte is only the length, two and more begin with the flags.
                length_only = missing == 1;
                if missing > 1 {
                    extra.push(0);
                    extra.resize(missing - 1, 0xff);
                }
            } else {
                extra.resize(extra.len() + missing, 0xff);
            }
        }
        let has_extra = length_only || !extra.is_empty();
        let (now, rest) = data.split_at(data.len().min(room));
        let how = match (has_extra, now.is_empty()) {
            (true, true) => 0x20,
            (true, false) => 0x30,
            _ => 0x10,
        };
        out.extend([0x47, a, b, how | *c]);
        if !now.is_empty() {
            *c = (*c + 1) & 15;
        }
        if has_extra {
            out.push(extra.len() as u8);
            out.extend(&extra);
        }
        out.extend(now);
        *data = rest;
    }

    fn pes(&mut self, pid: u16, kind: u8, data: &[u8], at: Duration, key: bool, out: &mut Vec<u8>) {
        let t = ticks(at);
        let size = data.len() + 8;
        // Zero means: until the next one. Pictures can be larger than the field.
        let size = if pid == VIDEO || size > 0xffff {
            0
        } else {
            size as u16
        };
        let mut all = vec![0, 0, 1, kind];
        all.extend(size.to_be_bytes());
        all.extend([0x80, 0x80, 5]);
        all.extend(stamp(t));
        all.extend(data);
        let mut rest = all.as_slice();
        // The clock runs a bit ahead of the picture, so that the TV has time to decode.
        let clock = (pid == VIDEO).then(|| t.saturating_sub(18_000));
        self.packet(pid, true, clock, key, &mut rest, out);
        while !rest.is_empty() {
            self.packet(pid, false, None, false, &mut rest, out);
        }
    }

    fn video(&mut self, data: &[u8], at: Duration, key: bool, out: &mut Vec<u8>) {
        // Says where a picture begins. Strict TVs want it.
        let mut all = vec![0, 0, 0, 1, 9, 0xf0];
        all.extend(data);
        self.pes(VIDEO, 0xe0, &all, at, key, out);
    }

    fn sound(&mut self, data: &[u8], at: Duration, out: &mut Vec<u8>) {
        let n = data.len() + 7;
        // AAC-LC, 48 kHz, two channels.
        let mut all = vec![
            0xff,
            0xf1,
            0x4c,
            0x80 | (n >> 11) as u8 & 3,
            (n >> 3) as u8,
            (n << 5) as u8 | 0x1f,
            0xfc,
        ];
        all.extend(data);
        self.pes(SOUND, 0xc0, &all, at, false, out);
    }

    /// Only the clock, while the picture stands still.
    fn clock(&mut self, at: Duration, out: &mut Vec<u8>) {
        let t = ticks(at).saturating_sub(18_000);
        self.packet(VIDEO, false, Some(t), false, &mut [].as_slice(), out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::codec::{VideoCodec, VideoDecoder};

    /// As fast as a sound card, also on a machine that sleeps too long.
    struct Tone(u32, Instant);
    impl Loopback for Tone {
        fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
            let due = Duration::from_micros(u64::from(self.0) * 1_000 / 48);
            std::thread::sleep(due.saturating_sub(self.1.elapsed()));
            for f in out.chunks_mut(2) {
                self.0 += 1;
                f.fill((self.0 as f32 * 0.0576).sin() * 0.4);
            }
            out.len()
        }
    }

    /// Reads packets back: for each stream its pieces, and checks that none is missing.
    fn read(ts: &[u8]) -> std::collections::HashMap<u16, Vec<Vec<u8>>> {
        let mut out = std::collections::HashMap::<u16, Vec<Vec<u8>>>::new();
        let mut last = std::collections::HashMap::<u16, u8>::new();
        assert_eq!(ts.len() % 188, 0);
        for p in ts.chunks(188) {
            assert_eq!(p[0], 0x47);
            let pid = u16::from_be_bytes([p[1], p[2]]) & 0x1fff;
            let (extra, data, count) = (p[3] & 0x20 != 0, p[3] & 0x10 != 0, p[3] & 15);
            if !data {
                continue;
            }
            if let Some(l) = last.insert(pid, count) {
                assert_eq!(count, (l + 1) & 15, "stream {pid}");
            }
            let from = if extra { 5 + usize::from(p[4]) } else { 4 };
            let all = out.entry(pid).or_default();
            if p[1] & 0x40 != 0 {
                all.push(Vec::new());
            }
            all.last_mut().unwrap().extend(&p[from..]);
        }
        out
    }

    #[test]
    fn a_tv_gets_pictures_and_sound_in_parts_and_in_one_piece() {
        let live = Live::start((640, 360), Some(Box::new(Tone(0, Instant::now()))));
        let long = live.follow();
        let to = live.sink();
        let feed = std::thread::spawn(move || {
            for n in 0..110u64 {
                // Higher than wide, like the screen of a phone.
                let mut f = Frame::new_blank(180, 320, n);
                f.y.fill(60 + (n % 100) as u8);
                to(Arc::new(f));
                std::thread::sleep(Duration::from_millis(33));
            }
        });
        let list = live.list();
        assert!(
            list.contains("#EXT-X-MEDIA-SEQUENCE:0") && list.contains("2.ts"),
            "{list}"
        );
        let mut all = Vec::new();
        for n in 0..3 {
            all.extend(live.part(n).unwrap().iter());
        }
        feed.join().unwrap();
        if let Ok(to) = std::env::var("YFPH_TS") {
            std::fs::write(to, &all).unwrap();
        }
        let got = read(&all);
        assert_eq!(got[&0][0][..4], [0, 0, 0xb0, 13]);
        assert_eq!(crc(&got[&0][0][1..17]), 0);
        let mut dec = VideoDecoder::new(VideoCodec::H264).unwrap();
        let mut seen = 0;
        for p in &got[&VIDEO] {
            assert_eq!(p[..4], [0, 0, 1, 0xe0]);
            if let Some(f) = dec.decode(&p[14..]).unwrap() {
                seen += 1;
                assert_eq!((f.width, f.height), (640, 360));
                // Black beside the picture, and the picture in the middle.
                assert!(f.y[10] < 30 && f.y[180 * 640 + 320] > 45);
            }
        }
        // A slow machine makes fewer of them.
        assert!(seen > 15, "{seen}");
        assert!(got[&SOUND].len() > 80, "{}", got[&SOUND].len());
        assert!(got[&SOUND].iter().all(|p| p[14..16] == [0xff, 0xf1]));
        // The long file has whole packets as well, and begins with the tables.
        let first = long.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(first[..4], [0x47, 0x40, 0, first[3]]);
        assert_eq!(first.len() % 188, 0);
    }
}

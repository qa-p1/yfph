//! Writes pictures into an MP4 file that every player opens.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use mp4::{
    AacConfig, AudioObjectType, AvcConfig, ChannelConfig, MediaConfig, Mp4Config, Mp4Sample,
    Mp4Writer, SampleFreqIndex, TrackConfig, TrackType,
};
use rusty_aac::{AacEncoder, AacEncoderConfig};

use super::codec::{VideoContent, VideoEncoder};
use super::frame::Frame;
use super::framing::{fit_i420, Size};
use super::MediaError;

/// Thousandths of a second.
const SCALE: u32 = 1_000;

struct Waiting {
    data: Vec<u8>,
    key: bool,
    at: Duration,
}

/// The sound of a film: one channel of 48 kHz.
struct Voice {
    encoder: AacEncoder,
    /// Finished parts wait until the file knows its picture, which comes first in it.
    ready: Vec<Vec<u8>>,
    at: u64,
}

const SOUND_RATE: u32 = 48_000;

pub struct Film {
    path: PathBuf,
    out: Mp4Writer<BufWriter<File>>,
    encoder: VideoEncoder,
    size: Size,
    began: Option<Duration>,
    /// A picture is written when the next one says how long it was to be seen.
    waiting: Option<Waiting>,
    has_track: bool,
    pictures: u64,
    voice: Option<Voice>,
}

fn io(e: impl std::fmt::Display) -> MediaError {
    MediaError::Io(e.to_string())
}

/// The `mp4` crate leaves the last part of the sound's description empty, where the standard wants
/// a length of one and the number two. Strict players refuse such a file.
fn mend_sound(path: &Path) -> std::io::Result<()> {
    let mut f = File::options().read(true).write(true).open(path)?;
    let len = f.metadata()?.len();
    // The description of the whole film stands at the end.
    let from = len.saturating_sub(8 * 1024 * 1024);
    f.seek(SeekFrom::Start(from))?;
    let mut end = Vec::new();
    f.read_to_end(&mut end)?;
    let Some(at) = end.windows(4).rposition(|w| w == b"esds") else {
        return Ok(());
    };
    let Some(size) = at.checked_sub(4).and_then(|s| end.get(s..at)) else {
        return Ok(());
    };
    let size = size.iter().fold(0usize, |n, b| n << 8 | usize::from(*b));
    let last = (at - 4 + size).saturating_sub(3);
    if end.get(last..last + 3) == Some(&[6, 0, 0]) {
        f.seek(SeekFrom::Start(from + last as u64))?;
        f.write_all(&[6, 1, 2])?;
    }
    Ok(())
}

/// The parts of a picture as the encoder gives them, without the marks between them.
fn parts(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            starts.push(i);
            i += 3;
        } else {
            i += 1;
        }
    }
    starts
        .iter()
        .enumerate()
        .map(|(n, &s)| {
            let end = starts.get(n + 1).copied().unwrap_or(data.len());
            let part = &data[s + 3..end];
            let zeros = part.iter().rev().take_while(|b| **b == 0).count();
            &part[..part.len() - zeros]
        })
        .filter(|p| !p.is_empty())
        .collect()
}

impl Film {
    /// `size` is made even. Pictures of another shape are cut to fit.
    pub fn create(path: &Path, size: (u32, u32), fps: u32) -> Result<Self, MediaError> {
        let size = Size {
            width: (size.0 & !1).clamp(16, 3_840),
            height: (size.1 & !1).clamp(16, 3_840),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let name = |s: &str| s.parse().map_err(io);
        let cfg = Mp4Config {
            major_brand: name("isom")?,
            minor_version: 512,
            compatible_brands: vec![name("isom")?, name("iso2")?, name("avc1")?, name("mp41")?],
            timescale: SCALE,
        };
        let file = BufWriter::new(File::create(path).map_err(io)?);
        // Clear enough for a full HD picture, and less for small ones.
        let bits = (size.width * size.height * 4).clamp(1_500_000, 12_000_000);
        Ok(Self {
            path: path.to_owned(),
            out: Mp4Writer::write_start(file, &cfg).map_err(io)?,
            encoder: VideoEncoder::new(VideoContent::Camera, bits, fps)?,
            size,
            began: None,
            waiting: None,
            has_track: false,
            pictures: 0,
            voice: None,
        })
    }

    /// The film also gets sound. Say so before the first picture.
    pub fn with_sound(mut self) -> Self {
        let mut encoder = AacEncoder::new(AacEncoderConfig {
            bitrate_bps: 80_000,
            ..Default::default()
        });
        encoder.set_streaming(true);
        self.voice = Some(Voice {
            encoder,
            ready: Vec::new(),
            at: 0,
        });
        self
    }

    /// Sound that follows what came before, from the first picture on. 48 kHz, one channel.
    pub fn push_sound(&mut self, mono: &[f32]) -> Result<(), MediaError> {
        let Some(v) = &mut self.voice else {
            return Ok(());
        };
        v.encoder
            .push_pcm(mono, 1, SOUND_RATE)
            .map_err(|e| MediaError::Codec(e.to_string()))?;
        self.write_sound()
    }

    fn write_sound(&mut self) -> Result<(), MediaError> {
        let Some(v) = &mut self.voice else {
            return Ok(());
        };
        while let Ok(p) = v.encoder.next_packet() {
            v.ready.push(p.data);
        }
        if !self.has_track {
            return Ok(());
        }
        for bytes in v.ready.drain(..) {
            let sample = Mp4Sample {
                start_time: v.at,
                duration: 1_024,
                rendering_offset: 0,
                is_sync: true,
                bytes: bytes.into(),
            };
            self.out.write_sample(2, &sample).map_err(io)?;
            v.at += 1_024;
        }
        Ok(())
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn pictures(&self) -> u64 {
        self.pictures
    }

    /// `at` only ever grows. `rotation` is how far the picture must be turned clockwise.
    pub fn push(&mut self, f: &Frame, rotation: u16, at: Duration) -> Result<(), MediaError> {
        let began = *self.began.get_or_insert(at);
        let at = at.saturating_sub(began);
        if self
            .waiting
            .as_ref()
            .is_some_and(|w| at.saturating_sub(w.at) < Duration::from_millis(1))
        {
            return Ok(());
        }
        let fitted;
        let f = if rotation == 0 && (f.width, f.height) == (self.size.width, self.size.height) {
            f
        } else {
            fitted = fit_i420(f, rotation, self.size, None);
            &fitted
        };
        // A full picture every two seconds, so that players can jump.
        let key = self.pictures.is_multiple_of(60) || self.waiting.is_none();
        let Some(p) = self.encoder.encode(f, key, at)? else {
            return Ok(());
        };
        if let Some(w) = self.waiting.take() {
            self.write(w, at)?;
        }
        self.waiting = Some(Waiting {
            data: p.data,
            key: p.key,
            at,
        });
        self.pictures += 1;
        Ok(())
    }

    fn write(&mut self, w: Waiting, until: Duration) -> Result<(), MediaError> {
        let all = parts(&w.data);
        let of = |kind: u8| all.iter().find(|p| p[0] & 31 == kind).map(|p| p.to_vec());
        if !self.has_track {
            let (Some(sps), Some(pps)) = (of(7), of(8)) else {
                return Err(MediaError::Codec(
                    "the first picture is not whole".to_owned(),
                ));
            };
            let track = TrackConfig {
                track_type: TrackType::Video,
                timescale: SCALE,
                language: "und".to_owned(),
                media_conf: MediaConfig::AvcConfig(AvcConfig {
                    width: self.size.width as u16,
                    height: self.size.height as u16,
                    seq_param_set: sps,
                    pic_param_set: pps,
                }),
            };
            self.out.add_track(&track).map_err(io)?;
            if self.voice.is_some() {
                let sound = TrackConfig {
                    track_type: TrackType::Audio,
                    timescale: SOUND_RATE,
                    language: "und".to_owned(),
                    media_conf: MediaConfig::AacConfig(AacConfig {
                        bitrate: 80_000,
                        profile: AudioObjectType::AacLowComplexity,
                        freq_index: SampleFreqIndex::Freq48000,
                        chan_conf: ChannelConfig::Mono,
                    }),
                };
                self.out.add_track(&sound).map_err(io)?;
            }
            self.has_track = true;
        }
        let mut bytes = Vec::with_capacity(w.data.len() + 16);
        // What describes the film is in its head already.
        for p in all.iter().filter(|p| !matches!(p[0] & 31, 7 | 8)) {
            bytes.extend_from_slice(&(p.len() as u32).to_be_bytes());
            bytes.extend_from_slice(p);
        }
        let sample = Mp4Sample {
            start_time: w.at.as_millis() as u64,
            duration: until.saturating_sub(w.at).as_millis().max(1) as u32,
            rendering_offset: 0,
            is_sync: w.key,
            bytes: bytes.into(),
        };
        self.out.write_sample(1, &sample).map_err(io)
    }

    /// Ends the file. Without this no player opens it. `None` when there was no picture.
    pub fn finish(mut self, at: Duration) -> Result<Option<PathBuf>, MediaError> {
        let end = at.saturating_sub(self.began.unwrap_or_default());
        if let Some(w) = self.waiting.take() {
            let end = end.max(w.at + Duration::from_millis(33));
            self.write(w, end)?;
        }
        if !self.has_track {
            drop(self.out);
            let _ = std::fs::remove_file(&self.path);
            return Ok(None);
        }
        if let Some(v) = &mut self.voice {
            v.encoder.finish();
        }
        self.write_sound()?;
        self.out.write_end().map_err(io)?;
        let has_sound = self.voice.is_some();
        self.out.into_writer().into_inner().map_err(io)?;
        if has_sound {
            mend_sound(&self.path).map_err(io)?;
        }
        Ok(Some(self.path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_has_its_sound() {
        let dir = std::env::temp_dir().join(format!("yfph_film_sound_{}", std::process::id()));
        let path = dir.join("a.mp4");
        let mut film = Film::create(&path, (160, 120), 10)
            .expect("create")
            .with_sound();
        for n in 0..20u64 {
            let t: Vec<f32> = (0..4_800)
                .map(|i| ((n * 4_800 + i) as f32 * 0.0576).sin() * 0.5)
                .collect();
            film.push(
                &Frame::new_blank(160, 120, n),
                0,
                Duration::from_millis(n * 100),
            )
            .expect("picture");
            film.push_sound(&t).expect("sound");
        }
        let made = film
            .finish(Duration::from_secs(2))
            .expect("finish")
            .expect("file");
        // A decoder that knows nothing of ours hears the tone of 440 Hz again.
        let pcm = crate::media::decode::load_mono(&made, 10).expect("sound");
        if std::env::var_os("YFPH_KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        assert!((95_000..100_000).contains(&pcm.len()), "{}", pcm.len());
        let mid = &pcm[24_000..72_000];
        let ups = mid.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((435..445).contains(&ups), "{ups}");
        let loud = mid.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((0.4..0.65).contains(&loud), "{loud}");
    }

    #[test]
    fn a_film_can_be_read_again() {
        let dir = std::env::temp_dir().join(format!("yfph_film_{}", std::process::id()));
        let path = dir.join("a.mp4");
        let mut film = Film::create(&path, (321, 240), 30).expect("create");
        for n in 0..70u64 {
            let mut f = Frame::new_blank(160, 120, n);
            f.y.fill((40 + n * 2) as u8);
            film.push(&f, 0, Duration::from_millis(5_000 + n * 40))
                .expect("push");
        }
        assert_eq!(film.pictures(), 70);
        let end = Duration::from_millis(5_000 + 70 * 40);
        let made = film.finish(end).expect("finish").expect("a file");
        let file = File::open(&made).expect("open");
        let size = file.metadata().expect("size").len();
        let mut r = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).expect("read");
        assert_eq!(r.duration(), Duration::from_millis(2_800));
        let t = &r.tracks()[&1];
        assert_eq!((t.width(), t.height(), t.sample_count()), (320, 240, 70));
        assert!((t.frame_rate() - 25.0).abs() < 0.5);
        let first = r.read_sample(1, 1).expect("sample").expect("first");
        assert!(first.is_sync);
        let last = r.read_sample(1, 70).expect("sample").expect("last");
        assert_eq!(last.start_time, 69 * 40);

        let none = Film::create(&dir.join("b.mp4"), (64, 64), 30).expect("create");
        assert!(none.finish(Duration::ZERO).expect("finish").is_none());
        assert!(!dir.join("b.mp4").exists());
        std::fs::remove_dir_all(dir).expect("clean up");
    }
}

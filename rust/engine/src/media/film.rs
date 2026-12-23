//! Writes pictures into an MP4 file that every player opens.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mp4::{AvcConfig, MediaConfig, Mp4Config, Mp4Sample, Mp4Writer, TrackConfig, TrackType};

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
}

fn io(e: impl std::fmt::Display) -> MediaError {
    MediaError::Io(e.to_string())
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
        })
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
        self.out.write_end().map_err(io)?;
        Ok(Some(self.path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

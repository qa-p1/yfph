//! Video and sound codecs: H.264 and VP8 pictures, Opus sound.

use std::time::{Duration, Instant};

use openh264::decoder::Decoder as H264Decoder;
use openh264::encoder::{
    BitRate, Complexity, Encoder as H264Encoder, EncoderConfig, FrameRate, FrameType,
    IntraFramePeriod, Profile, RateControlMode, SpsPpsStrategy, UsageType,
};
use openh264::formats::YUVSource;
use openh264::{OpenH264API, Timestamp};
use oxideav_vp8::Vp8DecoderState;

use crate::media::frame::Frame;
use crate::media::MediaError;

pub const OPUS_RATE: u32 = 48_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoCodec {
    H264,
    Vp8,
}

impl VideoCodec {
    pub fn label(self) -> &'static str {
        match self {
            VideoCodec::H264 => "H264",
            VideoCodec::Vp8 => "VP8",
        }
    }
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4))
}

enum DecoderKind {
    H264(Box<H264Decoder>),
    Vp8(Box<Vp8DecoderState>),
}

/// Turns received pictures back into I420. One per stream; pictures must come in order.
pub struct VideoDecoder {
    codec: VideoCodec,
    kind: DecoderKind,
    seq: u64,
}

impl VideoDecoder {
    pub fn new(codec: VideoCodec) -> Result<Self, MediaError> {
        let kind = match codec {
            VideoCodec::H264 => DecoderKind::H264(Box::new(
                H264Decoder::new().map_err(|e| MediaError::Codec(e.to_string()))?,
            )),
            VideoCodec::Vp8 => {
                DecoderKind::Vp8(Box::new(Vp8DecoderState::new().with_threads(threads())))
            }
        };
        Ok(Self {
            codec,
            kind,
            seq: 0,
        })
    }

    pub fn codec(&self) -> VideoCodec {
        self.codec
    }

    /// Decodes one picture. `Ok(None)` means the codec needs more data first.
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<Frame>, MediaError> {
        let frame = match &mut self.kind {
            DecoderKind::H264(d) => {
                let Some(yuv) = d
                    .decode(data)
                    .map_err(|e| MediaError::Codec(e.to_string()))?
                else {
                    return Ok(None);
                };
                let (w, h) = yuv.dimensions();
                let (sy, su, sv) = yuv.strides();
                let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
                Frame {
                    width: w as u32,
                    height: h as u32,
                    y: tight(yuv.y(), w, h, sy),
                    u: tight(yuv.u(), cw, ch, su),
                    v: tight(yuv.v(), cw, ch, sv),
                    seq: self.seq,
                    timestamp_us: 0,
                }
            }
            DecoderKind::Vp8(d) => {
                let out = d
                    .decode_frame(data)
                    .map_err(|e| MediaError::Codec(format!("{e:?}")))?;
                if d.last_frame_shown() == Some(false) {
                    return Ok(None);
                }
                Frame {
                    width: out.width,
                    height: out.height,
                    y: out.y,
                    u: out.u,
                    v: out.v,
                    seq: self.seq,
                    timestamp_us: 0,
                }
            }
        };
        self.seq += 1;
        Ok(Some(frame))
    }
}

/// Copies a plane row by row so that no padding is left between rows.
fn tight(src: &[u8], w: usize, h: usize, stride: usize) -> Vec<u8> {
    if stride == w {
        return src[..w * h].to_vec();
    }
    let mut out = Vec::with_capacity(w * h);
    for row in src.chunks(stride).take(h) {
        out.extend_from_slice(&row[..w]);
    }
    out
}

struct FrameSource<'a>(&'a Frame);

impl YUVSource for FrameSource<'_> {
    fn dimensions(&self) -> (usize, usize) {
        (self.0.width as usize, self.0.height as usize)
    }
    fn strides(&self) -> (usize, usize, usize) {
        let w = self.0.width as usize;
        (w, w.div_ceil(2), w.div_ceil(2))
    }
    fn y(&self) -> &[u8] {
        &self.0.y
    }
    fn u(&self) -> &[u8] {
        &self.0.u
    }
    fn v(&self) -> &[u8] {
        &self.0.v
    }
}

/// What the pictures show. Text needs other choices than a camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoContent {
    Camera,
    Screen,
}

/// H.264 encoder for pictures the computer sends to a phone.
pub struct VideoEncoder {
    inner: H264Encoder,
    content: VideoContent,
    fps: u32,
    bitrate: u32,
    changed: Option<Instant>,
}

/// One encoded picture.
#[derive(Debug, Clone)]
pub struct EncodedPicture {
    pub data: Vec<u8>,
    pub key: bool,
}

impl VideoEncoder {
    pub fn new(content: VideoContent, bitrate: u32, fps: u32) -> Result<Self, MediaError> {
        Ok(Self {
            inner: Self::build(content, bitrate, fps)?,
            content,
            fps,
            bitrate,
            changed: None,
        })
    }

    fn build(content: VideoContent, bitrate: u32, fps: u32) -> Result<H264Encoder, MediaError> {
        let cfg = EncoderConfig::new()
            .bitrate(BitRate::from_bps(bitrate.max(200_000)))
            .max_frame_rate(FrameRate::from_hz(fps.clamp(5, 60) as f32))
            .rate_control_mode(RateControlMode::Bitrate)
            .skip_frames(true)
            .profile(Profile::Baseline)
            .complexity(Complexity::Low)
            .sps_pps_strategy(SpsPpsStrategy::ConstantId)
            .intra_frame_period(IntraFramePeriod::from_num_frames(0))
            .scene_change_detect(true)
            .adaptive_quantization(content == VideoContent::Camera)
            .background_detection(content == VideoContent::Camera)
            .usage_type(match content {
                VideoContent::Camera => UsageType::CameraVideoRealTime,
                VideoContent::Screen => UsageType::ScreenContentRealTime,
            })
            .num_threads(threads() as u16);
        H264Encoder::with_api_config(OpenH264API::from_source(), cfg)
            .map_err(|e| MediaError::Codec(e.to_string()))
    }

    /// Follows the connection. Small changes, and changes within two seconds, are left alone,
    /// because each one starts again with a full picture.
    pub fn set_bitrate(&mut self, bitrate: u32) -> Result<(), MediaError> {
        let ratio = bitrate as f32 / self.bitrate.max(1) as f32;
        let small = (0.8..1.25).contains(&ratio);
        let recent = self
            .changed
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
        if small || recent {
            return Ok(());
        }
        self.inner = Self::build(self.content, bitrate, self.fps)?;
        self.bitrate = bitrate;
        self.changed = Some(Instant::now());
        Ok(())
    }

    pub fn bitrate(&self) -> u32 {
        self.bitrate
    }

    pub fn encode(
        &mut self,
        frame: &Frame,
        key: bool,
        at: Duration,
    ) -> Result<Option<EncodedPicture>, MediaError> {
        if !frame.width.is_multiple_of(2) || !frame.height.is_multiple_of(2) {
            return Err(MediaError::InvalidConfig(
                "picture size must be even".to_owned(),
            ));
        }
        if key {
            self.inner.force_intra_frame();
        }
        let bits = self
            .inner
            .encode_at(
                &FrameSource(frame),
                Timestamp::from_millis(at.as_millis() as u64),
            )
            .map_err(|e| MediaError::Codec(e.to_string()))?;
        let kind = bits.frame_type();
        if matches!(kind, FrameType::Skip | FrameType::Invalid) {
            return Ok(None);
        }
        let data = bits.to_vec();
        if data.is_empty() {
            return Ok(None);
        }
        Ok(Some(EncodedPicture {
            data,
            key: matches!(kind, FrameType::IDR | FrameType::I),
        }))
    }
}

/// Opus sound to 48 kHz samples. Fills lost packets so that a gap is not heard as a click.
pub struct SoundDecoder {
    inner: opus::Decoder,
    channels: usize,
    expected: Option<u64>,
    last_len: usize,
    buf: Vec<f32>,
}

/// More than this is a pause of the sender, not a loss.
const MAX_CONCEAL_SAMPLES: u64 = 5_760;

impl SoundDecoder {
    pub fn new(channels: usize) -> Result<Self, MediaError> {
        let ch = if channels == 2 {
            opus::Channels::Stereo
        } else {
            opus::Channels::Mono
        };
        Ok(Self {
            inner: opus::Decoder::new(OPUS_RATE, ch)
                .map_err(|e| MediaError::Codec(e.to_string()))?,
            channels: if channels == 2 { 2 } else { 1 },
            expected: None,
            last_len: 960,
            buf: vec![0.0; MAX_CONCEAL_SAMPLES as usize * 2],
        })
    }

    /// Decodes one packet that starts at `rtp` (48 kHz clock) and appends the samples to `out`.
    /// Returns how many samples per channel were made up for lost packets.
    pub fn decode(
        &mut self,
        rtp: u64,
        data: &[u8],
        out: &mut Vec<f32>,
    ) -> Result<usize, MediaError> {
        let mut made_up = 0usize;
        if let Some(expected) = self.expected {
            if rtp < expected {
                return Ok(0);
            }
            let gap = rtp - expected;
            if gap > 0 && gap <= MAX_CONCEAL_SAMPLES {
                let mut left = gap as usize;
                while left > 0 {
                    let step = left.min(self.last_len.max(120));
                    let last = left == step;
                    let want = step * self.channels;
                    let src: &[u8] = if last { data } else { &[] };
                    let n = self
                        .inner
                        .decode_float(src, &mut self.buf[..want], last)
                        .unwrap_or_else(|_| {
                            self.buf[..want].fill(0.0);
                            step
                        });
                    out.extend_from_slice(&self.buf[..n * self.channels]);
                    made_up += n;
                    left -= step;
                }
            }
        }
        let n = self
            .inner
            .decode_float(data, &mut self.buf, false)
            .map_err(|e| MediaError::Codec(e.to_string()))?;
        out.extend_from_slice(&self.buf[..n * self.channels]);
        self.last_len = n;
        self.expected = Some(rtp + n as u64);
        Ok(made_up)
    }
}

/// Opus encoder for sound the computer sends: 10 ms stereo blocks.
pub struct SoundEncoder {
    inner: opus::Encoder,
}

/// Samples per channel in one block.
pub const SOUND_BLOCK: usize = 480;

impl SoundEncoder {
    pub fn new(bitrate: i32) -> Result<Self, MediaError> {
        let mut inner = opus::Encoder::new(
            OPUS_RATE,
            opus::Channels::Stereo,
            opus::Application::LowDelay,
        )
        .map_err(|e| MediaError::Codec(e.to_string()))?;
        inner
            .set_bitrate(opus::Bitrate::Bits(bitrate))
            .map_err(|e| MediaError::Codec(e.to_string()))?;
        Ok(Self { inner })
    }

    /// `stereo` holds `SOUND_BLOCK` pairs, left first.
    pub fn encode(&mut self, stereo: &[f32]) -> Result<Vec<u8>, MediaError> {
        self.inner
            .encode_vec_float(stereo, 1_400)
            .map_err(|e| MediaError::Codec(e.to_string()))
    }
}

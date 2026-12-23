//! CameraLook video effects pipeline with byte-identical bypass, segmentation, blur, colour LUTs,
//! face-follow, and automatic 25 ms performance downgrade guard (M5).

pub mod blend;
pub mod filters;
pub mod follow;
pub mod segment;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::media::framing::{fit_i420, Size};
use crate::media::rtc::Frame;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum FxError {
    #[error("effects directory unavailable: {0}")]
    InvalidPath(String),
    #[error("background image error: {0}")]
    Background(String),
}

/// CameraLook settings passed from phone/computer UI to `Fx::apply`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CameraLook {
    #[serde(default)]
    pub brightness: f32,
    #[serde(default)]
    pub warmth: f32,
    /// `"none"`, `"blur"`, or a background image path / asset name.
    #[serde(default = "default_none")]
    pub background: String,
    #[serde(default = "default_blur")]
    pub blur: f32,
    /// `"none"`, `"warm"`, `"cool"`, `"cinema"`, `"crisp"`, `"mono"`, `"soft"`, `"vintage"`.
    #[serde(default = "default_none")]
    pub filter: String,
    #[serde(default)]
    pub follow: bool,
    #[serde(default)]
    pub skin_smooth: f32,
    #[serde(default)]
    pub face_light: f32,
}

fn default_none() -> String {
    "none".to_owned()
}
fn default_blur() -> f32 {
    0.5
}

impl Default for CameraLook {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            warmth: 0.0,
            background: "none".to_owned(),
            blur: 0.5,
            filter: "none".to_owned(),
            follow: false,
            skin_smooth: 0.0,
            face_light: 0.0,
        }
    }
}

impl CameraLook {
    /// True when every effect is turned off/neutral so frames bypass untouched byte-for-byte.
    pub fn is_off(&self) -> bool {
        self.brightness.abs() < 1e-4
            && self.warmth.abs() < 1e-4
            && (self.background.is_empty() || self.background.eq_ignore_ascii_case("none"))
            && (self.filter.is_empty() || self.filter.eq_ignore_ascii_case("none"))
            && !self.follow
            && self.skin_smooth.abs() < 1e-4
            && self.face_light.abs() < 1e-4
    }
}

/// Per-frame timing and auto-downgrade report returned by `Fx::apply`.
#[derive(Debug, Clone, PartialEq)]
pub struct FxTime {
    pub elapsed: Duration,
    pub bypassed: bool,
    pub quality_tier: u8,
    pub downgraded_notice: Option<String>,
}

/// Stateful video effects engine running on the computer (M5).
pub struct Fx {
    models_dir: PathBuf,
    segmenter: segment::Segmenter,
    follower: follow::FaceFollower,
    cached_bg: Option<(String, u32, u32, Frame)>,
    /// Rolling window of `(timestamp, elapsed_ms)` for 3-second >25 ms downgrade check.
    recent_ms: VecDeque<(Instant, f32)>,
    /// 0 = full quality (quarter-res blur), 1 = lower blur quality (eighth-res), 2 = reduced scale.
    quality_tier: u8,
}

impl Fx {
    pub fn new(models: &Path) -> Result<Self, FxError> {
        Ok(Self {
            models_dir: models.to_path_buf(),
            segmenter: segment::Segmenter::new(models),
            follower: follow::FaceFollower::new(),
            cached_bg: None,
            recent_ms: VecDeque::with_capacity(120),
            quality_tier: 0,
        })
    }

    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    pub fn quality_tier(&self) -> u8 {
        self.quality_tier
    }

    /// Applies `CameraLook` in place. When everything is off, returns immediately without touching a single byte!
    pub fn apply(&mut self, f: &mut Frame, s: &CameraLook) -> FxTime {
        let start = Instant::now();
        if s.is_off() {
            return FxTime {
                elapsed: start.elapsed(),
                bypassed: true,
                quality_tier: self.quality_tier,
                downgraded_notice: None,
            };
        }

        // 1. Background blur or custom background replacement using person cut-out mask.
        let bg_mode = s.background.trim();
        if !bg_mode.is_empty() && !bg_mode.eq_ignore_ascii_case("none") {
            let mask = self.segmenter.segment(f);
            if bg_mode.eq_ignore_ascii_case("blur") {
                let scale_div = match self.quality_tier {
                    0 => 4, // quarter-size copy
                    1 => 8, // lower blur quality
                    _ => 12,
                };
                blend::apply_background_blur(f, &mask, s.blur, scale_div);
            } else {
                let bg_path = PathBuf::from(bg_mode);
                let need_load = self
                    .cached_bg
                    .as_ref()
                    .is_none_or(|(p, w, h, _)| p != bg_mode || *w != f.width || *h != f.height);
                if need_load {
                    if let Ok(loaded) = blend::load_background_i420(&bg_path, f.width, f.height) {
                        self.cached_bg = Some((bg_mode.to_owned(), f.width, f.height, loaded));
                    }
                }
                if let Some((_, _, _, bg_frame)) = &self.cached_bg {
                    blend::apply_background_image(f, &mask, bg_frame);
                }
            }
        }

        // 2. Colour LUT filter + brightness + warmth + face light.
        let needs_lut = s.brightness.abs() > 1e-4
            || s.warmth.abs() > 1e-4
            || s.face_light.abs() > 1e-4
            || (!s.filter.is_empty() && !s.filter.eq_ignore_ascii_case("none"));
        if needs_lut {
            let lut = filters::ColorLut::build(&s.filter, s.brightness, s.warmth, s.face_light);
            lut.apply(f);
        }

        // 3. Optional skin smoothing.
        if s.skin_smooth > 0.01 {
            filters::apply_skin_smooth(f, s.skin_smooth);
        }

        // 4. Optional 5 Hz face-follow auto-framing (<= 2% width/frame, <= 2x zoom).
        if s.follow {
            let crop = self.follower.update(f, start);
            let out_size = Size {
                width: f.width,
                height: f.height,
            };
            *f = fit_i420(f, 0, out_size, Some(crop));
        }

        let elapsed = start.elapsed();
        let notice = self.record_timing(start, elapsed.as_secs_f32() * 1000.0);

        FxTime {
            elapsed,
            bypassed: false,
            quality_tier: self.quality_tier,
            downgraded_notice: notice,
        }
    }

    fn record_timing(&mut self, now: Instant, ms: f32) -> Option<String> {
        self.recent_ms.push_back((now, ms));
        while let Some(&(t, _)) = self.recent_ms.front() {
            if now.duration_since(t) > Duration::from_secs(3) {
                self.recent_ms.pop_front();
            } else {
                break;
            }
        }
        if self.recent_ms.len() >= 15 {
            let avg =
                self.recent_ms.iter().map(|(_, m)| *m).sum::<f32>() / self.recent_ms.len() as f32;
            let span = now.duration_since(self.recent_ms.front().map_or(now, |&(t, _)| t));
            if span >= Duration::from_secs(3) && avg > 25.0 && self.quality_tier < 2 {
                self.quality_tier += 1;
                self.recent_ms.clear();
                return Some(if self.quality_tier == 1 {
                    "Lowered blur quality to keep video smooth.".to_owned()
                } else {
                    "Lowered effect scale to keep video smooth.".to_owned()
                });
            }
        }
        None
    }
}

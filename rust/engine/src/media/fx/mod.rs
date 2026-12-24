//! The look of a camera: background, filter, face light, smooth skin, eye line, following the face
//! and zoom by hand signs. With everything off a picture passes untouched. When a computer is too
//! slow for it, the look gets simpler, never the picture jerky.

pub mod blend;
pub mod eyes;
pub mod filters;
pub mod follow;
pub mod segment;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::media::framing::{fit_i420, Rect, Size};
use crate::media::rtc::Frame;
use crate::vision::face::{Finder, Reader, Spot};
use crate::vision::gesture::{self, Gesture, Held};
use crate::vision::hand::Hands;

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
    /// `"none"`, `"blur"`, `"green"`, or the name of a file in the background folders.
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
    /// Moves the eyes a little so that they look into the lens.
    #[serde(default)]
    pub eye_contact: bool,
    /// Two fingers zoom in, a fist zooms out again.
    #[serde(default)]
    pub gesture_zoom: bool,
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
            eye_contact: false,
            gesture_zoom: false,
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
            && !self.eye_contact
            && !self.gesture_zoom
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

/// The look of one camera, with what it remembers from picture to picture.
pub struct Fx {
    backgrounds: Vec<PathBuf>,
    models: PathBuf,
    segmenter: Lazy<segment::Segmenter>,
    finder: Lazy<Finder>,
    reader: Lazy<Reader>,
    hands: Lazy<Hands>,
    follower: follow::FaceFollower,
    eyes: eyes::EyeLine,
    held: Held,
    /// The zoom that hand signs asked for, and where it is on the way there.
    zoom: (f32, f32),
    /// Where the face was last found, and what was found there.
    face: Option<Spot>,
    face_at: Option<Instant>,
    count: u64,
    missing: Option<String>,
    cached_bg: Option<(String, u32, u32, Frame)>,
    /// The last seconds, to see whether this computer is fast enough.
    recent_ms: VecDeque<(Instant, f32)>,
    /// 0 is the full look; higher is simpler.
    quality_tier: u8,
}

/// A model that is opened when it is first needed, and not asked for again if it is not there.
enum Lazy<T> {
    New,
    Open(T),
    Missing,
}

impl<T> Lazy<T> {
    fn get(
        &mut self,
        open: impl FnOnce() -> Result<T, String>,
        missing: &mut Option<String>,
    ) -> Option<&mut T> {
        if matches!(self, Self::New) {
            *self = match open() {
                Ok(t) => Self::Open(t),
                Err(e) => {
                    log::warn!("look: {e}");
                    *missing = Some(
                        "A file of yfph is missing, so part of the look does not work. \
                         Install yfph again."
                            .to_owned(),
                    );
                    Self::Missing
                }
            };
        }
        match self {
            Self::Open(t) => Some(t),
            _ => None,
        }
    }
}

/// How often the place of the face is looked up; in between it glides.
const FACE_EVERY: Duration = Duration::from_millis(120);
/// How far two fingers zoom in.
const HAND_ZOOM: f32 = 1.6;

impl Fx {
    pub fn new(models: &Path, backgrounds: &[PathBuf]) -> Result<Self, FxError> {
        Ok(Self {
            backgrounds: backgrounds.to_vec(),
            models: models.to_path_buf(),
            segmenter: Lazy::New,
            finder: Lazy::New,
            reader: Lazy::New,
            hands: Lazy::New,
            follower: follow::FaceFollower::new(),
            eyes: eyes::EyeLine::default(),
            held: Held::default(),
            zoom: (1.0, 1.0),
            face: None,
            face_at: None,
            count: 0,
            missing: None,
            cached_bg: None,
            recent_ms: VecDeque::with_capacity(120),
            quality_tier: 0,
        })
    }

    /// A background by its name: `green`, or a file of the background folders. A name that is not
    /// there any more is a calm grey, never the room.
    fn background(&self, name: &str, w: u32, h: u32) -> Frame {
        let mut plain = Frame::new_blank(w, h, 0);
        if name == "green" {
            plain.y.fill(145);
            plain.u.fill(54);
            plain.v.fill(34);
            return plain;
        }
        let safe = crate::features::files::safe_name(name);
        let found = self.backgrounds.iter().find_map(|d| {
            [safe.clone(), format!("{safe}.png"), format!("{safe}.jpg")]
                .into_iter()
                .map(|n| d.join(n))
                .find(|p| p.is_file())
        });
        match found.map(|p| blend::load_background_i420(&p, w, h)) {
            Some(Ok(f)) => f,
            other => {
                if let Some(Err(e)) = other {
                    log::warn!("background {safe}: {e}");
                }
                plain.y.fill(60);
                plain.u.fill(134);
                plain.v.fill(124);
                plain
            }
        }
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

        self.count += 1;
        let size = (f.width as f32, f.height as f32);

        // Everything that is measured comes first, from the untouched picture.
        let bg_mode = s.background.trim();
        let wants_bg = !bg_mode.is_empty() && !bg_mode.eq_ignore_ascii_case("none");
        let mask = if wants_bg {
            if matches!(&self.segmenter, Lazy::Open(m) if !m.fits(f)) {
                self.segmenter = Lazy::New;
            }
            let fresh = self.quality_tier == 0 || self.count.is_multiple_of(2);
            let models = &self.models;
            self.segmenter
                .get(|| segment::Segmenter::open(models, f), &mut self.missing)
                .map(|m| m.segment(f, fresh))
        } else {
            None
        };
        if s.follow || s.face_light > 0.01 || s.skin_smooth > 0.01 {
            self.find_face(f, start);
        }
        if s.eye_contact && self.quality_tier < 2 {
            let models = &self.models;
            let face = self
                .reader
                .get(|| Reader::open(models), &mut self.missing)
                .and_then(|r| r.read(f));
            self.eyes.apply(f, face.as_ref());
        }
        if s.gesture_zoom && self.count.is_multiple_of(3) {
            let models = &self.models;
            if let Some(h) = self.hands.get(|| Hands::open(models), &mut self.missing) {
                let shown = h.read(f, 1).first().and_then(gesture::shown);
                match self.held.feed(shown) {
                    Some(Gesture::Two) => self.zoom.0 = HAND_ZOOM,
                    Some(Gesture::Fist) => self.zoom.0 = 1.0,
                    _ => {}
                }
            }
        } else if !s.gesture_zoom {
            self.zoom.0 = 1.0;
        }

        // The face, before the colours change.
        if let Some(face) = &self.face {
            let at = filters::Oval {
                cx: face.cx,
                cy: face.cy - face.h * 0.05,
                rx: face.w * 0.55,
                ry: face.h * 0.72,
            };
            if s.skin_smooth > 0.01 {
                filters::skin_smooth(f, at, s.skin_smooth);
            }
            if s.face_light > 0.01 {
                filters::face_light(f, at, s.face_light);
            }
        }

        if let Some(mask) = mask {
            if bg_mode.eq_ignore_ascii_case("blur") {
                let scale_div = if self.quality_tier == 0 { 4 } else { 8 };
                blend::apply_background_blur(f, &mask, s.blur, scale_div);
            } else {
                let need_load = self
                    .cached_bg
                    .as_ref()
                    .is_none_or(|(p, w, h, _)| p != bg_mode || *w != f.width || *h != f.height);
                if need_load {
                    let made = self.background(bg_mode, f.width, f.height);
                    self.cached_bg = Some((bg_mode.to_owned(), f.width, f.height, made));
                }
                if let Some((_, _, _, bg_frame)) = &self.cached_bg {
                    blend::apply_background_image(f, &mask, bg_frame);
                }
            }
        }

        if s.brightness.abs() > 1e-4
            || s.warmth.abs() > 1e-4
            || (!s.filter.is_empty() && !s.filter.eq_ignore_ascii_case("none"))
        {
            filters::ColorLut::build(&s.filter, s.brightness, s.warmth).apply(f);
        }

        // Last, the part of the picture to show.
        self.zoom.1 += (self.zoom.0 - self.zoom.1) * 0.12;
        let crop = if s.follow {
            Some(self.follower.update(self.face.as_ref(), size, start))
        } else {
            None
        };
        let near = self.zoom.1;
        if crop.is_some() || near > 1.01 {
            let c = crop.unwrap_or(Rect {
                x: 0.0,
                y: 0.0,
                w: 1.0,
                h: 1.0,
            });
            let (w, h) = (c.w / near, c.h / near);
            let crop = Rect {
                x: c.x + (c.w - w) / 2.0,
                y: c.y + (c.h - h) / 2.0,
                w,
                h,
            };
            let out = Size {
                width: f.width,
                height: f.height,
            };
            *f = fit_i420(f, 0, out, Some(crop));
        }

        let elapsed = start.elapsed();
        let notice = self
            .missing
            .take()
            .or_else(|| self.record_timing(start, elapsed.as_secs_f32() * 1000.0));

        FxTime {
            elapsed,
            bypassed: false,
            quality_tier: self.quality_tier,
            downgraded_notice: notice,
        }
    }

    fn find_face(&mut self, f: &Frame, now: Instant) {
        if self
            .face_at
            .is_some_and(|t| now.duration_since(t) < FACE_EVERY)
        {
            return;
        }
        self.face_at = Some(now);
        let models = &self.models;
        let found = self
            .finder
            .get(|| Finder::open(models), &mut self.missing)
            .and_then(|m| m.find(f).into_iter().next());
        self.face = match (self.face, found) {
            // A calm place for the light: only part of the way each time.
            (Some(a), Some(b)) if (a.cx - b.cx).abs() < a.w => {
                let go = |x: f32, y: f32| x + (y - x) * 0.5;
                Some(Spot {
                    cx: go(a.cx, b.cx),
                    cy: go(a.cy, b.cy),
                    w: go(a.w, b.w),
                    h: go(a.h, b.h),
                    ..b
                })
            }
            (_, b) => b,
        };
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
                    "The look is a little simpler now, to keep the video smooth.".to_owned()
                } else {
                    "This computer is slow for this look. Turn parts of it off for a smoother video.".to_owned()
                });
            }
        }
        None
    }
}

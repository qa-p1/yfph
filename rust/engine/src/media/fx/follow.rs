//! 5 Hz face-follow auto-framing controller (M5):
//! moves crop smoothly, never faster than 2% of frame width per frame, and caps zoom at 2.0x.

use std::time::{Duration, Instant};

use crate::media::framing::Rect;
use crate::media::rtc::Frame;

const DETECT_INTERVAL: Duration = Duration::from_millis(200); // 5 Hz
const MAX_STEP_FRAC: f32 = 0.02; // <= 2% of width per frame
const MAX_ZOOM: f32 = 2.0;

pub struct FaceFollower {
    cur_cx: f32,
    cur_cy: f32,
    cur_zoom: f32,
    target_cx: f32,
    target_cy: f32,
    target_zoom: f32,
    last_detect: Option<Instant>,
}

impl Default for FaceFollower {
    fn default() -> Self {
        Self::new()
    }
}

impl FaceFollower {
    pub fn new() -> Self {
        Self {
            cur_cx: 0.5,
            cur_cy: 0.45,
            cur_zoom: 1.0,
            target_cx: 0.5,
            target_cy: 0.45,
            target_zoom: 1.0,
            last_detect: None,
        }
    }

    /// Updates face target at up to 5 Hz and steps the smooth crop window toward it.
    pub fn update(&mut self, frame: &Frame, now: Instant) -> Rect {
        let should_detect = self
            .last_detect
            .is_none_or(|t| now.duration_since(t) >= DETECT_INTERVAL);
        if should_detect {
            self.last_detect = Some(now);
            if let Some((cx, cy, zoom)) = detect_face_centroid(frame) {
                self.target_cx = cx.clamp(0.15, 0.85);
                self.target_cy = cy.clamp(0.15, 0.85);
                self.target_zoom = zoom.clamp(1.0, MAX_ZOOM);
            }
        }
        self.step_toward(self.target_cx, self.target_cy, self.target_zoom)
    }

    /// Steps current crop center & zoom toward an explicit target (used both internally and by unit tests).
    pub fn step_toward(&mut self, target_cx: f32, target_cy: f32, target_zoom: f32) -> Rect {
        let clamped_zoom = target_zoom.clamp(1.0, MAX_ZOOM);
        let dx = (target_cx - self.cur_cx).clamp(-MAX_STEP_FRAC, MAX_STEP_FRAC);
        let dy = (target_cy - self.cur_cy).clamp(-MAX_STEP_FRAC, MAX_STEP_FRAC);
        let dz = (clamped_zoom - self.cur_zoom).clamp(-0.02, 0.02);

        self.cur_cx = (self.cur_cx + dx).clamp(0.0, 1.0);
        self.cur_cy = (self.cur_cy + dy).clamp(0.0, 1.0);
        self.cur_zoom = (self.cur_zoom + dz).clamp(1.0, MAX_ZOOM);

        let w = (1.0 / self.cur_zoom).clamp(1.0 / MAX_ZOOM, 1.0);
        let h = w;
        let x = (self.cur_cx - w * 0.5).clamp(0.0, 1.0 - w);
        let y = (self.cur_cy - h * 0.5).clamp(0.0, 1.0 - h);
        Rect { x, y, w, h }
    }

    pub fn current_center(&self) -> (f32, f32) {
        (self.cur_cx, self.cur_cy)
    }

    pub fn current_zoom(&self) -> f32 {
        self.cur_zoom
    }
}

/// Lightweight skin-tone + upper-frame centroid detector (works in O(1) on subsampled 64x36 grid).
fn detect_face_centroid(frame: &Frame) -> Option<(f32, f32, f32)> {
    let sw = frame.width.max(1) as usize;
    let sh = frame.height.max(1) as usize;
    let suv_w = sw.div_ceil(2);
    let gw = 64usize;
    let gh = 36usize;

    let mut sum_x = 0.0f32;
    let mut sum_y = 0.0f32;
    let mut count = 0.0f32;

    for gy in 0..gh {
        let sy = (gy * sh) / gh;
        let uv_row = (sy / 2) * suv_w;
        for gx in 0..gw {
            let sx = (gx * sw) / gw;
            let u = frame.u.get(uv_row + (sx / 2)).copied().unwrap_or(128);
            let v = frame.v.get(uv_row + (sx / 2)).copied().unwrap_or(128);
            if (77..=127).contains(&u) && (133..=173).contains(&v) {
                sum_x += (gx as f32 + 0.5) / gw as f32;
                sum_y += (gy as f32 + 0.5) / gh as f32;
                count += 1.0;
            }
        }
    }

    if count < 6.0 {
        return None;
    }
    let frac = count / (gw * gh) as f32;
    // Zoom in gently when the face occupies a small portion of the frame, never beyond 2.0x.
    let zoom = (0.16 / frac.max(0.04)).sqrt().clamp(1.0, MAX_ZOOM);
    Some((sum_x / count, sum_y / count, zoom))
}

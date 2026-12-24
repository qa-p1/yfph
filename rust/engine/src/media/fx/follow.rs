//! Keeps the face in the middle: moves the window softly, never faster than 2% of frame width per frame, and caps zoom at 2.0x.

use std::time::{Duration, Instant};

use crate::media::framing::Rect;
use crate::vision::face::Spot;

/// Without a face for this long, the whole room is shown again.
const LOST_AFTER: Duration = Duration::from_secs(3);
const MAX_STEP_FRAC: f32 = 0.02; // <= 2% of width per frame
const MAX_ZOOM: f32 = 2.0;

pub struct FaceFollower {
    cur_cx: f32,
    cur_cy: f32,
    cur_zoom: f32,
    target_cx: f32,
    target_cy: f32,
    target_zoom: f32,
    last_seen: Option<Instant>,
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
            last_seen: None,
        }
    }

    /// Moves the window towards the face, `size` being the picture's.
    pub fn update(&mut self, face: Option<&Spot>, size: (f32, f32), now: Instant) -> Rect {
        if let Some(f) = face {
            self.last_seen = Some(now);
            let (cx, cy) = (f.cx / size.0, f.cy / size.1);
            let far = (cx - self.target_cx).abs().max((cy - self.target_cy).abs());
            // Small movements of a talking head do not move the picture.
            if far > 0.04 {
                self.target_cx = cx;
                self.target_cy = cy + f.h / size.1 * 0.25;
            }
            let zoom = (0.34 / (f.h / size.1).max(0.05)).clamp(1.0, MAX_ZOOM);
            if (zoom - self.target_zoom).abs() > 0.15 {
                self.target_zoom = zoom;
            }
        } else if self
            .last_seen
            .is_some_and(|t| now.duration_since(t) > LOST_AFTER)
        {
            (self.target_cx, self.target_cy, self.target_zoom) = (0.5, 0.5, 1.0);
        }
        self.step_toward(self.target_cx, self.target_cy, self.target_zoom)
    }

    /// Steps current crop center & zoom toward an explicit target (used both internally and by unit tests).
    pub fn step_toward(&mut self, target_cx: f32, target_cy: f32, target_zoom: f32) -> Rect {
        let clamped_zoom = target_zoom.clamp(1.0, MAX_ZOOM);
        // A part of the way each time: it starts and stops softly.
        let step = |d: f32| (d * 0.08).clamp(-MAX_STEP_FRAC, MAX_STEP_FRAC);
        let dx = step(target_cx - self.cur_cx);
        let dy = step(target_cy - self.cur_cy);
        let dz = step(clamped_zoom - self.cur_zoom);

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

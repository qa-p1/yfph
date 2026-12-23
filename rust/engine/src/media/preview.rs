//! Window preview encoder: converts I420 to RGBA <= 640 px wide at <= 15 fps, strictly gated on
//! active watchers and skipping frames whenever the consumer is slow (M7).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use yfph_core::model::DeviceId;

use crate::media::rtc::Frame;
use crate::session::PreviewFrame;

pub const MAX_PREVIEW_WIDTH: u32 = 640;
pub const MAX_PREVIEW_FPS: u32 = 15;
const MIN_INTERVAL: Duration = Duration::from_micros(1_000_000 / MAX_PREVIEW_FPS as u64);

pub struct PreviewEncoder {
    watchers: AtomicUsize,
    last_emit: Option<Instant>,
    min_interval: Duration,
}

impl Default for PreviewEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewEncoder {
    pub fn new() -> Self {
        Self {
            watchers: AtomicUsize::new(0),
            last_emit: None,
            min_interval: MIN_INTERVAL,
        }
    }

    pub fn add_watcher(&self) {
        self.watchers.fetch_add(1, Ordering::Relaxed);
    }

    pub fn remove_watcher(&self) {
        loop {
            let cur = self.watchers.load(Ordering::Relaxed);
            if cur == 0 {
                break;
            }
            if self
                .watchers
                .compare_exchange_weak(cur, cur - 1, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                break;
            }
        }
    }

    pub fn watcher_count(&self) -> usize {
        self.watchers.load(Ordering::Relaxed)
    }

    /// Encodes `frame` to a <=640w RGBA [`PreviewFrame`] at most 15 times/sec and ONLY while at
    /// least one UI client is watching.
    pub fn encode_if_due(
        &mut self,
        device_id: &DeviceId,
        frame: &Frame,
        now: Instant,
    ) -> Option<PreviewFrame> {
        if self.watchers.load(Ordering::Relaxed) == 0 {
            return None;
        }
        if let Some(prev) = self.last_emit {
            if now.duration_since(prev) < self.min_interval {
                return None;
            }
        }
        self.last_emit = Some(now);
        Some(i420_to_preview_rgba(device_id, frame))
    }
}

/// Scales an I420 frame down to at most 640 px wide and converts BT.601 YUV -> RGBA.
pub fn i420_to_preview_rgba(device_id: &DeviceId, frame: &Frame) -> PreviewFrame {
    i420_to_rgba(device_id, frame, MAX_PREVIEW_WIDTH)
}

/// The same for pictures at most `most` wide.
pub fn i420_to_rgba(device_id: &DeviceId, frame: &Frame, most: u32) -> PreviewFrame {
    let sw = frame.width.max(1);
    let sh = frame.height.max(1);
    let (dw, dh) = if sw > most {
        let w = most;
        let h = ((sh as u64 * w as u64) / sw as u64).max(1) as u32;
        (w, h)
    } else {
        (sw, sh)
    };

    let mut rgba = vec![255u8; (dw as usize) * (dh as usize) * 4];
    let suv_w = (sw as usize).div_ceil(2);
    for dy in 0..dh as usize {
        let sy = (dy * sh as usize) / dh as usize;
        for dx in 0..dw as usize {
            let sx = (dx * sw as usize) / dw as usize;
            let y = frame.y.get(sy * sw as usize + sx).copied().unwrap_or(16) as i32;
            let uv_idx = (sy / 2) * suv_w + (sx / 2);
            let u = frame.u.get(uv_idx).copied().unwrap_or(128) as i32 - 128;
            let v = frame.v.get(uv_idx).copied().unwrap_or(128) as i32 - 128;

            let c = (y - 16).max(0);
            let r = ((298 * c + 409 * v + 128) >> 8).clamp(0, 255) as u8;
            let g = ((298 * c - 100 * u - 208 * v + 128) >> 8).clamp(0, 255) as u8;
            let b = ((298 * c + 516 * u + 128) >> 8).clamp(0, 255) as u8;

            let idx = (dy * dw as usize + dx) * 4;
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
    }

    PreviewFrame {
        device_id: device_id.clone(),
        width: dw as u16,
        height: dh as u16,
        rgba,
    }
}

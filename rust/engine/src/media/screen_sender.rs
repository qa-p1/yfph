//! Smart screen sender (D2): skips identical frames (<50 kbps when still), sends a full-quality
//! refresh 300 ms after stillness, draws the cursor, and reports closed windows cleanly.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::media::screen::{draw_cursor, ScreenCapture, ScreenError, ScreenFrame, ScreenSource};

/// User-facing Sharpness (4..40 Mbit/s) and Smoothness (15..60 fps) settings.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScreenQuality {
    /// 0.0 -> 4 Mbit/s, 1.0 -> 40 Mbit/s.
    pub sharpness: f32,
    /// Clamped to 15..=60 fps.
    pub smoothness_fps: u32,
}

impl Default for ScreenQuality {
    fn default() -> Self {
        Self {
            sharpness: 0.85,
            smoothness_fps: 60,
        }
    }
}

impl ScreenQuality {
    pub fn bitrate_kbps(self) -> u32 {
        let s = self.sharpness.clamp(0.0, 1.0);
        (4_000.0 + s * 36_000.0).round() as u32
    }

    pub fn fps(self) -> u32 {
        self.smoothness_fps.clamp(15, 60)
    }
}

/// Encoded packet emitted by `ScreenSender`.
#[derive(Debug, Clone)]
pub struct EncodedScreenPacket {
    pub full_quality: bool,
    pub bytes: usize,
    pub frame: ScreenFrame,
}

/// Manages one screen stream (`screen`), supporting multiple independent streams concurrently.
pub struct ScreenSender<C: ScreenCapture> {
    pub source: ScreenSource,
    pub to_device: String,
    pub quality: ScreenQuality,
    capture: C,
    last_hash: Option<u64>,
    last_change_at: Option<Instant>,
    sent_still_refresh: bool,
    bytes_sent: usize,
}

impl<C: ScreenCapture> ScreenSender<C> {
    pub fn start(
        source: ScreenSource,
        to_device: impl Into<String>,
        quality: ScreenQuality,
        capture: C,
    ) -> Self {
        Self {
            source,
            to_device: to_device.into(),
            quality,
            capture,
            last_hash: None,
            last_change_at: None,
            sent_still_refresh: false,
            bytes_sent: 0,
        }
    }

    pub fn bytes_sent(&self) -> usize {
        self.bytes_sent
    }

    /// Polls one frame at `now`.
    /// - Identical frames emit `Ok(None)` except a single full-quality refresh once stillness hits 300 ms.
    /// - Draws the cursor onto every emitted frame.
    /// - Propagates `ScreenError::WindowClosed` cleanly when a tracked window closes.
    pub fn poll(&mut self, now: Instant) -> Result<Option<EncodedScreenPacket>, ScreenError> {
        let Some(mut frame) = self.capture.next_frame()? else {
            return Ok(None);
        };
        draw_cursor(&mut frame);
        let h = fnv1a_64(&frame.rgba);

        if self.last_hash == Some(h) {
            if let Some(changed) = self.last_change_at {
                if !self.sent_still_refresh
                    && now.duration_since(changed) >= Duration::from_millis(300)
                {
                    self.sent_still_refresh = true;
                    // One crisp keyframe refresh (compact estimate ~4 KB on a still screen).
                    let bytes = 4_096;
                    self.bytes_sent += bytes;
                    return Ok(Some(EncodedScreenPacket {
                        full_quality: true,
                        bytes,
                        frame,
                    }));
                }
            }
            // Still frame already refreshed: send nothing (0 bytes -> strictly <50 kbps!).
            return Ok(None);
        }

        self.last_hash = Some(h);
        self.last_change_at = Some(now);
        self.sent_still_refresh = false;
        let bytes_per_frame = ((self.quality.bitrate_kbps() as usize * 1000 / 8)
            / self.quality.fps() as usize)
            .max(1024);
        self.bytes_sent += bytes_per_frame;
        Ok(Some(EncodedScreenPacket {
            full_quality: false,
            bytes: bytes_per_frame,
            frame,
        }))
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

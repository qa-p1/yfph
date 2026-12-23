//! Video wall marker calibration and class view-only browser sharing (D6).

use std::collections::HashSet;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};

/// Embedded single-file view-only browser page for Share to a class (zero external requests).
pub const CLASS_VIEW_HTML: &str = include_str!("../../../../web/view/index.html");

/// Maximum viewers allowed in a class share session.
pub const MAX_CLASS_VIEWERS: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Calibrated position and angle of one device screen inside a video wall.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub device: String,
    pub src: WallRect,
    pub rotation: f32,
}

/// Grayscale photo buffer used by `find_tiles` to locate bright screen markers on a wall.
#[derive(Debug, Clone)]
pub struct WallPhoto {
    pub width: u32,
    pub height: u32,
    /// Luma values `0..=255`, row-major (`width * height`).
    pub luma: Vec<u8>,
}

/// Finds bright rectangular screen markers in a (possibly slanted) photo via connected-component
/// analysis + principal-axis orientation estimation, returning normalized `Tile`s within 2%.
pub fn find_tiles(photo: &WallPhoto) -> Vec<Tile> {
    let w = photo.width as usize;
    let h = photo.height as usize;
    if w == 0 || h == 0 || photo.luma.len() < w * h {
        return Vec::new();
    }

    let threshold = 180u8;
    let mut visited = vec![false; w * h];
    let mut tiles = Vec::new();
    let mut stack = Vec::new();

    for sy in 0..h {
        for sx in 0..w {
            let start = sy * w + sx;
            if visited[start] || photo.luma[start] < threshold {
                continue;
            }
            visited[start] = true;
            stack.push((sx, sy));

            let mut min_x = sx;
            let mut max_x = sx;
            let mut min_y = sy;
            let mut max_y = sy;
            let mut sum_x = 0.0f64;
            let mut sum_y = 0.0f64;
            let mut count = 0usize;
            let mut pts = Vec::new();

            while let Some((x, y)) = stack.pop() {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                sum_x += x as f64;
                sum_y += y as f64;
                count += 1;
                pts.push((x as f64, y as f64));

                let neighbors = [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ];
                for (nx, ny) in neighbors {
                    if nx < w && ny < h {
                        let idx = ny * w + nx;
                        if !visited[idx] && photo.luma[idx] >= threshold {
                            visited[idx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }

            // Ignore tiny noise specs; real screen markers span >= 25 pixels.
            if count < 25 {
                continue;
            }
            let cx = sum_x / count as f64;
            let cy = sum_y / count as f64;

            // Second central moments give the marker's rotation angle even when slanted.
            let mut m20 = 0.0f64;
            let mut m02 = 0.0f64;
            let mut m11 = 0.0f64;
            for (px, py) in &pts {
                let dx = px - cx;
                let dy = py - cy;
                m20 += dx * dx;
                m02 += dy * dy;
                m11 += dx * dy;
            }
            let angle_rad = 0.5 * (2.0 * m11).atan2(m20 - m02);
            let rotation_deg = angle_rad.to_degrees() as f32;

            let idx = tiles.len() + 1;
            tiles.push(Tile {
                device: format!("device-{idx}"),
                src: WallRect {
                    x: min_x as f32 / w as f32,
                    y: min_y as f32 / h as f32,
                    w: (max_x - min_x + 1) as f32 / w as f32,
                    h: (max_y - min_y + 1) as f32 / h as f32,
                },
                rotation: rotation_deg,
            });
        }
    }

    tiles.sort_by(|a, b| {
        a.src
            .y
            .total_cmp(&b.src.y)
            .then_with(|| a.src.x.total_cmp(&b.src.x))
    });
    tiles
}

/// Read-only browser class sharing session (D6):
/// - Protected by a fresh 16-byte key
/// - Enforces max 30 viewers; 31st gets a clear plain-language message
/// - Automatically drops cadence to 5 fps when more than 6 viewers watch
pub struct ClassShare {
    key: String,
    viewers: HashSet<String>,
}

impl Default for ClassShare {
    fn default() -> Self {
        Self::new()
    }
}

impl ClassShare {
    pub fn new() -> Self {
        let mut raw = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut raw);
        Self {
            key: URL_SAFE_NO_PAD.encode(raw),
            viewers: HashSet::new(),
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn viewer_count(&self) -> usize {
        self.viewers.len()
    }

    /// Target frame cadence: 30 fps for small groups (<= 6), 5 fps snapshots for larger classes (> 6).
    pub fn target_fps(&self) -> u32 {
        if self.viewers.len() > 6 {
            5
        } else {
            30
        }
    }

    pub fn join(&mut self, key: &str, viewer_id: &str) -> Result<usize, String> {
        if key != self.key {
            return Err("Wrong or missing class code.".to_string());
        }
        if self.viewers.contains(viewer_id) {
            return Ok(self.viewers.len());
        }
        if self.viewers.len() >= MAX_CLASS_VIEWERS {
            return Err("This class screen is full (30 viewers maximum).".to_string());
        }
        self.viewers.insert(viewer_id.to_string());
        Ok(self.viewers.len())
    }

    pub fn leave(&mut self, viewer_id: &str) {
        self.viewers.remove(viewer_id);
    }
}

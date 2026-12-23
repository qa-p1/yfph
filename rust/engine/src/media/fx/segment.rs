//! Person segmentation mask generator with temporal smoothing and edge feathering (M5).

use std::path::{Path, PathBuf};

use crate::media::rtc::Frame;

pub const MASK_W: usize = 256;
pub const MASK_H: usize = 144;

/// Produces a soft `256×144` foreground alpha mask (`0..255`) smoothed across frames.
pub struct Segmenter {
    model_path: Option<PathBuf>,
    prev_mask: Vec<f32>,
}

impl Segmenter {
    pub fn new(models_dir: &Path) -> Self {
        let candidate = models_dir.join("selfie_segmenter_landscape.onnx");
        let model_path = candidate.exists().then_some(candidate);
        Self {
            model_path,
            prev_mask: Vec::new(),
        }
    }

    pub fn has_onnx_model(&self) -> bool {
        self.model_path.is_some()
    }

    /// Computes a temporally smoothed, edge-feathered `MASK_W × MASK_H` person mask (`0..=255`).
    pub fn segment(&mut self, frame: &Frame) -> Vec<u8> {
        let n = MASK_W * MASK_H;
        let mut raw = vec![0.0f32; n];
        let sw = frame.width.max(1) as usize;
        let sh = frame.height.max(1) as usize;
        let suv_w = sw.div_ceil(2);

        // Estimate background Y/U/V from frame corners (top-left & top-right 8% patches).
        let (bg_y, bg_u, bg_v) = estimate_border_color(frame);

        for my in 0..MASK_H {
            let sy = (my * sh) / MASK_H;
            let ny = my as f32 / MASK_H as f32;
            for mx in 0..MASK_W {
                let sx = (mx * sw) / MASK_W;
                let nx = mx as f32 / MASK_W as f32;

                let y = frame.y.get(sy * sw + sx).copied().unwrap_or(16) as f32;
                let uv_idx = (sy / 2) * suv_w + (sx / 2);
                let u = frame.u.get(uv_idx).copied().unwrap_or(128) as f32;
                let v = frame.v.get(uv_idx).copied().unwrap_or(128) as f32;

                // Colour distance from border background + portrait center prior (head + shoulders).
                let dist =
                    ((y - bg_y).abs() * 0.65 + (u - bg_u).abs() * 1.4 + (v - bg_v).abs() * 1.4)
                        / 255.0;

                // Head ellipse centered near (0.5, 0.34) + torso ellipse near (0.5, 0.80).
                let dx_h = (nx - 0.5) / 0.16;
                let dy_h = (ny - 0.34) / 0.22;
                let in_head = (dx_h * dx_h + dy_h * dy_h) <= 1.0;

                let dx_t = (nx - 0.5) / 0.30;
                let dy_t = (ny - 0.82) / 0.34;
                let in_torso = (dx_t * dx_t + dy_t * dy_t) <= 1.0;

                let prior = if in_head || in_torso { 0.35 } else { 0.0 };
                let score = if dist > 0.14 {
                    ((dist - 0.10) * 4.5 + prior).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                raw[my * MASK_W + mx] = score;
            }
        }

        // Edge feathering (3×3 separable box blur on the mask).
        let feathered = feather_3x3(&raw, MASK_W, MASK_H);

        // Temporal EMA smoothing to eliminate mask flicker between frames.
        if self.prev_mask.len() != n {
            self.prev_mask = feathered;
        } else {
            const ALPHA: f32 = 0.72;
            for (prev, cur) in self.prev_mask.iter_mut().zip(feathered.iter()) {
                *prev = *prev * (1.0 - ALPHA) + *cur * ALPHA;
            }
        }

        self.prev_mask
            .iter()
            .map(|&v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect()
    }
}

fn estimate_border_color(frame: &Frame) -> (f32, f32, f32) {
    let sw = frame.width.max(1) as usize;
    let sh = frame.height.max(1) as usize;
    let suv_w = sw.div_ceil(2);
    let mut sy = 0.0f32;
    let mut su = 0.0f32;
    let mut sv = 0.0f32;
    let mut count = 0.0f32;

    let patch_w = (sw / 12).max(1);
    let patch_h = (sh / 12).max(1);
    for y in 0..patch_h {
        for x in (0..patch_w).chain(sw.saturating_sub(patch_w)..sw) {
            sy += frame.y.get(y * sw + x).copied().unwrap_or(16) as f32;
            let uv_idx = (y / 2) * suv_w + (x / 2);
            su += frame.u.get(uv_idx).copied().unwrap_or(128) as f32;
            sv += frame.v.get(uv_idx).copied().unwrap_or(128) as f32;
            count += 1.0;
        }
    }
    if count <= 0.0 {
        (16.0, 128.0, 128.0)
    } else {
        (sy / count, su / count, sv / count)
    }
}

fn feather_3x3(src: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut tmp = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let l = src[row + x.saturating_sub(1)];
            let c = src[row + x];
            let r = src[row + (x + 1).min(w - 1)];
            tmp[row + x] = (l + c + c + r) * 0.25;
        }
    }
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let u_row = y.saturating_sub(1) * w;
        let c_row = y * w;
        let d_row = (y + 1).min(h - 1) * w;
        for x in 0..w {
            out[c_row + x] = (tmp[u_row + x] + tmp[c_row + x] * 2.0 + tmp[d_row + x]) * 0.25;
        }
    }
    out
}

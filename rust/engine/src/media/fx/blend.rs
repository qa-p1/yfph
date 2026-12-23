//! Fast quarter-resolution background blur and background image compositing in I420 (M5).

use std::path::Path;

use crate::media::fx::segment::{MASK_H, MASK_W};
use crate::media::rtc::Frame;

/// Quarter-res (or eighth-res when downgraded) separable box blur on a planar buffer.
pub fn blur_plane_downsampled(
    plane: &[u8],
    w: usize,
    h: usize,
    scale_div: usize,
    radius: usize,
) -> (Vec<u8>, usize, usize) {
    let div = scale_div.max(2);
    let sw = (w / div).max(1);
    let sh = (h / div).max(1);
    let mut small = vec![0u8; sw * sh];

    for sy in 0..sh {
        let y = (sy * div).min(h - 1);
        let src_row = y * w;
        let dst_row = sy * sw;
        for sx in 0..sw {
            let x = (sx * div).min(w - 1);
            small[dst_row + sx] = plane[src_row + x];
        }
    }

    let r = radius.clamp(1, 12);
    // Two-pass separable box blur closely approximates Gaussian blur in O(sw * sh).
    let mut tmp = vec![0u8; sw * sh];
    for _ in 0..2 {
        // Horizontal pass with sliding sum.
        for y in 0..sh {
            let row = y * sw;
            let mut acc: u32 = 0;
            let mut count: u32 = 0;
            for x in 0..=r.min(sw - 1) {
                acc += small[row + x] as u32;
                count += 1;
            }
            for x in 0..sw {
                tmp[row + x] = (acc / count.max(1)) as u8;
                if x + r + 1 < sw {
                    acc += small[row + x + r + 1] as u32;
                    count += 1;
                }
                if x >= r {
                    acc -= small[row + x - r] as u32;
                    count -= 1;
                }
            }
        }
        // Vertical pass with sliding sum.
        for x in 0..sw {
            let mut acc: u32 = 0;
            let mut count: u32 = 0;
            for y in 0..=r.min(sh - 1) {
                acc += tmp[y * sw + x] as u32;
                count += 1;
            }
            for y in 0..sh {
                small[y * sw + x] = (acc / count.max(1)) as u8;
                if y + r + 1 < sh {
                    acc += tmp[(y + r + 1) * sw + x] as u32;
                    count += 1;
                }
                if y >= r {
                    acc -= tmp[(y - r) * sw + x] as u32;
                    count -= 1;
                }
            }
        }
    }

    (small, sw, sh)
}

/// Blends the person (`mask == 255`) over a quarter-res blurred copy of `frame`.
pub fn apply_background_blur(frame: &mut Frame, mask: &[u8], strength: f32, scale_div: usize) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let uv_w = w.div_ceil(2);
    let uv_h = h.div_ceil(2);
    let radius = ((strength.clamp(0.05, 1.0) * 6.0).round() as usize).max(1);

    let (by, bw, bh) = blur_plane_downsampled(&frame.y, w, h, scale_div, radius);
    let (bu, buw, buh) =
        blur_plane_downsampled(&frame.u, uv_w, uv_h, scale_div.max(2), radius.max(1));
    let (bv, bvw, bvh) =
        blur_plane_downsampled(&frame.v, uv_w, uv_h, scale_div.max(2), radius.max(1));

    // Blend luma plane: foreground pixel kept verbatim when mask == 255, background blurred when mask == 0.
    for y in 0..h {
        let my = (y * MASK_H) / h;
        let by_row = ((y * bh) / h) * bw;
        let row = y * w;
        let m_row = my * MASK_W;
        for x in 0..w {
            let mx = (x * MASK_W) / w;
            let alpha = mask[m_row + mx] as u16;
            if alpha == 255 {
                continue;
            }
            let bg = by[by_row + (x * bw) / w] as u16;
            if alpha == 0 {
                frame.y[row + x] = bg as u8;
            } else {
                let fg = frame.y[row + x] as u16;
                frame.y[row + x] = ((fg * alpha + bg * (255 - alpha)) / 255) as u8;
            }
        }
    }

    for y in 0..uv_h {
        let my = (y * MASK_H) / uv_h;
        let bu_row = ((y * buh) / uv_h) * buw;
        let bv_row = ((y * bvh) / uv_h) * bvw;
        let row = y * uv_w;
        let m_row = my * MASK_W;
        for x in 0..uv_w {
            let mx = (x * MASK_W) / uv_w;
            let alpha = mask[m_row + mx] as u16;
            if alpha == 255 {
                continue;
            }
            let u_bg = bu[bu_row + (x * buw) / uv_w] as u16;
            let v_bg = bv[bv_row + (x * bvw) / uv_w] as u16;
            if alpha == 0 {
                frame.u[row + x] = u_bg as u8;
                frame.v[row + x] = v_bg as u8;
            } else {
                let u_fg = frame.u[row + x] as u16;
                let v_fg = frame.v[row + x] as u16;
                frame.u[row + x] = ((u_fg * alpha + u_bg * (255 - alpha)) / 255) as u8;
                frame.v[row + x] = ((v_fg * alpha + v_bg * (255 - alpha)) / 255) as u8;
            }
        }
    }
}

/// Loads a PNG/JPEG background image and converts it to planar I420 at `(width, height)`.
pub fn load_background_i420(path: &Path, width: u32, height: u32) -> Result<Frame, String> {
    let img = image::open(path)
        .map_err(|e| format!("Could not read background image: {e}"))?
        .resize_exact(width, height, image::imageops::FilterType::Triangle)
        .to_rgb8();

    let w = width as usize;
    let h = height as usize;
    let uv_w = w.div_ceil(2);
    let uv_h = h.div_ceil(2);
    let mut y_plane = vec![16u8; w * h];
    let mut u_plane = vec![128u8; uv_w * uv_h];
    let mut v_plane = vec![128u8; uv_w * uv_h];

    for py in 0..h {
        for px in 0..w {
            let rgb = img.get_pixel(px as u32, py as u32);
            let r = rgb[0] as i32;
            let g = rgb[1] as i32;
            let b = rgb[2] as i32;
            let yv = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16).clamp(16, 235) as u8;
            y_plane[py * w + px] = yv;
            if py.is_multiple_of(2) && px.is_multiple_of(2) {
                let uv = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128).clamp(16, 240) as u8;
                let vv = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128).clamp(16, 240) as u8;
                let idx = (py / 2) * uv_w + (px / 2);
                u_plane[idx] = uv;
                v_plane[idx] = vv;
            }
        }
    }

    Ok(Frame {
        width,
        height,
        y: y_plane,
        u: u_plane,
        v: v_plane,
        seq: 0,
        timestamp_us: 0,
    })
}

/// Replaces pixels outside the person `mask` with `bg` (same dimensions as `frame`).
pub fn apply_background_image(frame: &mut Frame, mask: &[u8], bg: &Frame) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if bg.width != frame.width || bg.height != frame.height {
        return;
    }
    let uv_w = w.div_ceil(2);
    let uv_h = h.div_ceil(2);

    for y in 0..h {
        let m_row = ((y * MASK_H) / h) * MASK_W;
        let row = y * w;
        for x in 0..w {
            let alpha = mask[m_row + (x * MASK_W) / w] as u16;
            if alpha == 255 {
                continue;
            }
            let bg_y = bg.y[row + x] as u16;
            let fg_y = frame.y[row + x] as u16;
            frame.y[row + x] = ((fg_y * alpha + bg_y * (255 - alpha)) / 255) as u8;
        }
    }
    for y in 0..uv_h {
        let m_row = ((y * MASK_H) / uv_h) * MASK_W;
        let row = y * uv_w;
        for x in 0..uv_w {
            let alpha = mask[m_row + (x * MASK_W) / uv_w] as u16;
            if alpha == 255 {
                continue;
            }
            let fg_u = frame.u[row + x] as u16;
            let fg_v = frame.v[row + x] as u16;
            let bg_u = bg.u[row + x] as u16;
            let bg_v = bg.v[row + x] as u16;
            frame.u[row + x] = ((fg_u * alpha + bg_u * (255 - alpha)) / 255) as u8;
            frame.v[row + x] = ((fg_v * alpha + bg_v * (255 - alpha)) / 255) as u8;
        }
    }
}

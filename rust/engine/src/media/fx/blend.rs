//! Fast quarter-resolution background blur and background image compositing in I420 (M5).

use std::path::Path;

use crate::media::fx::segment::Mask;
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

fn mix(front: u8, back: u8, a: u8) -> u8 {
    let a = u16::from(a);
    ((u16::from(front) * a + u16::from(back) * (255 - a) + 127) / 255) as u8
}

/// Blurs everything that is not the person.
pub fn apply_background_blur(frame: &mut Frame, mask: &Mask, strength: f32, scale_div: usize) {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let radius = ((strength.clamp(0.05, 1.0) * 9.0).round() as usize).max(1);
    let (uv_w, uv_h) = (w.div_ceil(2), h.div_ceil(2));
    let half = (scale_div / 2).max(2);
    for (plane, m, w, h, div) in [
        (&mut frame.y, &mask.y, w, h, scale_div),
        (&mut frame.u, &mask.uv, uv_w, uv_h, half),
        (&mut frame.v, &mask.uv, uv_w, uv_h, half),
    ] {
        let (small, sw, sh) = blur_plane_downsampled(plane, w, h, div, radius);
        let places: Vec<(usize, usize, u32)> = (0..w).map(|x| between(x, w, sw)).collect();
        for y in 0..h {
            let (y0, y1, ty) = between(y, h, sh);
            let row = y * w;
            for x in 0..w {
                let a = m[row + x];
                if a == 255 {
                    continue;
                }
                let (x0, x1, tx) = places[x];
                let line = |r: usize| {
                    u32::from(small[r * sw + x0]) * (256 - tx) + u32::from(small[r * sw + x1]) * tx
                };
                let back = ((line(y0) * (256 - ty) + line(y1) * ty) >> 16) as u8;
                plane[row + x] = mix(plane[row + x], back, a);
            }
        }
    }
}

/// Which two small pixels a big one lies between, and how far, in 256 steps.
fn between(i: usize, n: usize, s: usize) -> (usize, usize, u32) {
    let p = (((i * 2 + 1) * s * 128) / n).saturating_sub(128);
    let a = (p / 256).min(s - 1);
    (a, (a + 1).min(s - 1), (p % 256) as u32)
}

/// Loads a PNG/JPEG background image and makes it `(width, height)` big. What does not fit is cut off.
pub fn load_background_i420(path: &Path, width: u32, height: u32) -> Result<Frame, String> {
    let img = image::open(path)
        .map_err(|e| format!("Could not read background image: {e}"))?
        .resize_to_fill(width, height, image::imageops::FilterType::Triangle)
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

/// Puts `bg`, which is as big as the picture, behind the person.
pub fn apply_background_image(frame: &mut Frame, mask: &Mask, bg: &Frame) {
    if bg.width != frame.width || bg.height != frame.height {
        return;
    }
    for (front, back, m) in [
        (&mut frame.y, &bg.y, &mask.y),
        (&mut frame.u, &bg.u, &mask.uv),
        (&mut frame.v, &bg.v, &mask.uv),
    ] {
        for ((f, b), a) in front.iter_mut().zip(back).zip(m) {
            *f = mix(*f, *b, *a);
        }
    }
}

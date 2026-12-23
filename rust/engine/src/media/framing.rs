//! Video rotation, aspect-ratio placement, blurred pillarbox fitting, and 2-second "reconnecting"
//! still generator guaranteeing fixed virtual camera output size (M4).

use crate::media::rtc::Frame;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Exact destination and source crop rectangles computed by [`place`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Destination rectangle inside the fixed output frame (`out`).
    pub dst: Rect,
    /// Normalized crop rectangle inside the rotated source (`0..1`).
    pub src_crop: Rect,
    /// Effective source dimensions after applying `rotation`.
    pub rotated_src: Size,
    /// True when an upright (portrait) source sits inside a wider output frame and needs blurred side pillars.
    pub pillarbox_blur: bool,
    /// Normalized clockwise rotation in degrees (`0`, `90`, `180`, `270`).
    pub rotation: u16,
}

/// Computes exact placement for `src` rotated by `rotation` (0/90/180/270) inside fixed output `out`.
///
/// - Landscape / near-landscape sources fill `out` edge-to-edge (center-cropping excess aspect).
/// - Upright (portrait, `rot_w < rot_h`) sources inside a landscape output (`out.w > out.h`) fit full
///   height centered horizontally with `pillarbox_blur = true` so nothing is cut off or stretched.
pub fn place(src: Size, rotation: u16, out: Size, crop: Option<Rect>) -> Placement {
    let norm_rot = (rotation % 360) / 90 * 90;
    let rotated = if norm_rot == 90 || norm_rot == 270 {
        Size {
            width: src.height.max(1),
            height: src.width.max(1),
        }
    } else {
        Size {
            width: src.width.max(1),
            height: src.height.max(1),
        }
    };

    let base_crop = crop.unwrap_or(Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    });
    let eff_w = (rotated.width as f32 * base_crop.w).max(1.0);
    let eff_h = (rotated.height as f32 * base_crop.h).max(1.0);
    let src_aspect = eff_w / eff_h;
    let out_w = out.width.max(1) as f32;
    let out_h = out.height.max(1) as f32;
    let out_aspect = out_w / out_h;

    let is_portrait_in_landscape = src_aspect < 0.95 && out_aspect > 1.05;
    if is_portrait_in_landscape {
        // Fit full height and center horizontally with blurred pillarbox sides.
        let dst_h = out_h;
        let dst_w = (out_h * src_aspect).round().clamp(1.0, out_w);
        let dst_x = ((out_w - dst_w) * 0.5).floor();
        Placement {
            dst: Rect {
                x: dst_x,
                y: 0.0,
                w: dst_w,
                h: dst_h,
            },
            src_crop: base_crop,
            rotated_src: rotated,
            pillarbox_blur: true,
            rotation: norm_rot,
        }
    } else {
        // Fill edges (cover) without stretching by center-cropping the source slightly if aspect differs.
        let mut src_crop = base_crop;
        if (src_aspect - out_aspect).abs() > 0.001 {
            if src_aspect > out_aspect {
                let keep_w = base_crop.w * (out_aspect / src_aspect);
                src_crop.x = base_crop.x + (base_crop.w - keep_w) * 0.5;
                src_crop.w = keep_w;
            } else {
                let keep_h = base_crop.h * (src_aspect / out_aspect);
                src_crop.y = base_crop.y + (base_crop.h - keep_h) * 0.5;
                src_crop.h = keep_h;
            }
        }
        Placement {
            dst: Rect {
                x: 0.0,
                y: 0.0,
                w: out_w,
                h: out_h,
            },
            src_crop,
            rotated_src: rotated,
            pillarbox_blur: false,
            rotation: norm_rot,
        }
    }
}

/// Turns, crops and fits `src` into a picture of exactly `out_size`. An upright picture gets soft,
/// darker sides, so that a call always sees a full picture.
pub fn fit_i420(src: &Frame, rotation: u16, out_size: Size, crop: Option<Rect>) -> Frame {
    let p = place(
        Size {
            width: src.width,
            height: src.height,
        },
        rotation,
        out_size,
        crop,
    );
    let whole = (p.src_crop.w - 1.0).abs() < 1e-4 && (p.src_crop.h - 1.0).abs() < 1e-4;
    if p.rotation == 0
        && !p.pillarbox_blur
        && src.width == out_size.width
        && src.height == out_size.height
        && whole
    {
        return src.clone();
    }

    let (ow, oh) = (out_size.width as usize, out_size.height as usize);
    let mut out = Frame::new_blank(out_size.width, out_size.height, src.seq);
    out.timestamp_us = src.timestamp_us;

    // Everything that is written starts on an even pixel, so that colour and light stay together.
    let x0 = (p.dst.x.max(0.0) as usize).min(ow) & !1;
    let y0 = (p.dst.y.max(0.0) as usize).min(oh) & !1;
    let dw = (p.dst.w.round() as usize).min(ow - x0);
    let dh = (p.dst.h.round() as usize).min(oh - y0);
    if dw == 0 || dh == 0 {
        return out;
    }
    if p.rotation == 0 && !p.pillarbox_blur {
        scale_i420(src, p.src_crop, &mut out, (x0, y0, dw, dh));
        return out;
    }
    // First smaller, and only then turned: that is a third of the work.
    let lying = matches!(p.rotation, 90 | 270);
    let (sw, sh) = if lying { (dh, dw) } else { (dw, dh) };
    let mut part = Frame::new_blank(sw as u32, sh as u32, src.seq);
    scale_i420(
        src,
        unturned(p.src_crop, p.rotation),
        &mut part,
        (0, 0, sw, sh),
    );
    if p.rotation != 0 {
        part = rotate_i420(&part, p.rotation);
    }
    if p.pillarbox_blur {
        soft_sides(&part, &mut out, (x0, dw));
    }
    let half = |n: usize| n.div_ceil(2);
    for (from, to, w, h, x, y, row) in [
        (&part.y, &mut out.y, dw, dh, x0, y0, ow),
        (
            &part.u,
            &mut out.u,
            half(dw),
            half(dh),
            x0 / 2,
            y0 / 2,
            half(ow),
        ),
        (
            &part.v,
            &mut out.v,
            half(dw),
            half(dh),
            x0 / 2,
            y0 / 2,
            half(ow),
        ),
    ] {
        for j in 0..h {
            to[(y + j) * row + x..][..w].copy_from_slice(&from[j * w..][..w]);
        }
    }
    out
}

/// The same part of a picture before it was turned.
fn unturned(r: Rect, rotation: u16) -> Rect {
    match rotation {
        90 => Rect {
            x: r.y,
            y: 1.0 - r.x - r.w,
            w: r.h,
            h: r.w,
        },
        180 => Rect {
            x: 1.0 - r.x - r.w,
            y: 1.0 - r.y - r.h,
            ..r
        },
        270 => Rect {
            x: 1.0 - r.y - r.h,
            y: r.x,
            w: r.h,
            h: r.w,
        },
        _ => r,
    }
}

/// Scales the part `crop` of `src` into `area` (x, y, width, height) of `out`. x and y are even.
fn scale_i420(
    src: &Frame,
    crop: Rect,
    out: &mut Frame,
    (x, y, w, h): (usize, usize, usize, usize),
) {
    let (sw, sh, ow) = (src.width as usize, src.height as usize, out.width as usize);
    let light = Plane {
        data: &src.y,
        w: sw,
        h: sh,
    };
    scale_plane(&light, crop, &mut out.y, ow, (x, y, w, h));
    let area = (x / 2, y / 2, w.div_ceil(2), h.div_ceil(2));
    for (from, to) in [(&src.u, &mut out.u), (&src.v, &mut out.v)] {
        let colour = Plane {
            data: from,
            w: sw.div_ceil(2),
            h: sh.div_ceil(2),
        };
        scale_plane(&colour, crop, to, ow.div_ceil(2), area);
    }
}

/// Turns a picture clockwise by 90, 180 or 270 degrees.
pub fn rotate_i420(src: &Frame, rotation: u16) -> Frame {
    let (w, h) = (src.width as usize, src.height as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let (nw, nh) = if rotation == 180 { (w, h) } else { (h, w) };
    Frame {
        width: nw as u32,
        height: nh as u32,
        y: rotate_plane(&src.y, w, h, rotation),
        u: rotate_plane(&src.u, cw, ch, rotation),
        v: rotate_plane(&src.v, cw, ch, rotation),
        seq: src.seq,
        timestamp_us: src.timestamp_us,
    }
}

fn rotate_plane(src: &[u8], w: usize, h: usize, rotation: u16) -> Vec<u8> {
    if rotation == 180 {
        let mut out = src[..w * h].to_vec();
        out.reverse();
        return out;
    }
    // Small squares keep both the read and the written memory close together.
    const TILE: usize = 32;
    let mut out = vec![0u8; w * h];
    for ty in (0..h).step_by(TILE) {
        for tx in (0..w).step_by(TILE) {
            for y in ty..(ty + TILE).min(h) {
                let row = &src[y * w..(y + 1) * w];
                for (x, &px) in row.iter().enumerate().take((tx + TILE).min(w)).skip(tx) {
                    let at = if rotation == 90 {
                        x * h + (h - 1 - y)
                    } else {
                        (w - 1 - x) * h + y
                    };
                    out[at] = px;
                }
            }
        }
    }
    out
}

/// One plane of a picture without gaps between rows.
pub struct Plane<'a> {
    pub data: &'a [u8],
    pub w: usize,
    pub h: usize,
}

/// Scales the part `crop` (0..1) of `src` smoothly into `area` (x, y, width, height) of `dst`.
pub fn scale_plane(
    src: &Plane<'_>,
    crop: Rect,
    dst: &mut [u8],
    dst_w: usize,
    area: (usize, usize, usize, usize),
) {
    let (ax, ay, aw, ah) = area;
    if aw == 0 || ah == 0 || src.w == 0 || src.h == 0 {
        return;
    }
    // Positions in 1/128 pixels, sampled at pixel centres.
    let steps = |n: usize, from: f32, len: f32, size: usize| -> Vec<(u32, u16)> {
        let scale = len * size as f32 / n as f32;
        let start = from * size as f32;
        (0..n)
            .map(|i| {
                let at = (start + (i as f32 + 0.5) * scale - 0.5).clamp(0.0, (size - 1) as f32);
                let whole = at as u32;
                let part = ((at - whole as f32) * 128.0) as u16;
                if whole as usize + 1 >= size {
                    ((size.max(2) - 2) as u32, if size > 1 { 128 } else { 0 })
                } else {
                    (whole, part)
                }
            })
            .collect()
    };
    let cols = steps(aw, crop.x, crop.w, src.w);
    let rows = steps(ah, crop.y, crop.h, src.h);
    let mut line = vec![0u16; src.w + 1];
    let mut last = None;
    for (j, &(sy, fy)) in rows.iter().enumerate() {
        if last != Some((sy, fy)) {
            last = Some((sy, fy));
            let a = &src.data[sy as usize * src.w..][..src.w];
            let next = (sy as usize + 1).min(src.h - 1);
            let b = &src.data[next * src.w..][..src.w];
            for ((l, &pa), &pb) in line.iter_mut().zip(a).zip(b) {
                *l = u16::from(pa) * (128 - fy) + u16::from(pb) * fy;
            }
            line[src.w] = line[src.w - 1];
        }
        let to = &mut dst[(ay + j) * dst_w + ax..][..aw];
        for (px, &(sx, fx)) in to.iter_mut().zip(&cols) {
            let l = u32::from(line[sx as usize]);
            let r = u32::from(line[sx as usize + 1]);
            *px = ((l * u32::from(128 - fx) + r * u32::from(fx) + 8_192) >> 14) as u8;
        }
    }
}

/// Fills `out` left and right of the picture, which starts at `x0` and is `dw` wide, with a very soft, darker copy of
/// its middle.
fn soft_sides(src: &Frame, out: &mut Frame, (x0, dw): (usize, usize)) {
    const W: usize = 32;
    const H: usize = 18;
    let aspect = src.width as f32 / src.height.max(1) as f32;
    let keep = (aspect * out.height as f32 / out.width.max(1) as f32).min(1.0);
    let crop = Rect {
        x: 0.0,
        y: (1.0 - keep) / 2.0,
        w: 1.0,
        h: keep,
    };
    let (ow, oh) = (out.width as usize, out.height as usize);
    let (sw, sh) = (src.width as usize, src.height as usize);
    let planes = [
        (&src.y, sw, sh, &mut out.y, ow, oh, true),
        (
            &src.u,
            sw.div_ceil(2),
            sh.div_ceil(2),
            &mut out.u,
            ow.div_ceil(2),
            oh.div_ceil(2),
            false,
        ),
        (
            &src.v,
            sw.div_ceil(2),
            sh.div_ceil(2),
            &mut out.v,
            ow.div_ceil(2),
            oh.div_ceil(2),
            false,
        ),
    ];
    for (from, w, h, to, tw, th, light) in planes {
        let mut small = average(from, w, h, crop, W, H);
        for _ in 0..2 {
            small = blur3(&small, W, H);
        }
        if light {
            for v in &mut small {
                *v = 16 + (v.saturating_sub(16) as u16 * 5 / 10) as u8;
            }
        }
        let small = Plane {
            data: &small,
            w: W,
            h: H,
        };
        let (x0, x1) = if light {
            (x0, x0 + dw)
        } else {
            (x0 / 2, x0 / 2 + dw.div_ceil(2))
        };
        for (from, to_x) in [(0, x0), (x1.min(tw), tw)] {
            let part = Rect {
                x: from as f32 / tw as f32,
                y: 0.0,
                w: (to_x - from) as f32 / tw as f32,
                h: 1.0,
            };
            scale_plane(&small, part, to, tw, (from, 0, to_x - from, th));
        }
    }
}

fn average(src: &[u8], w: usize, h: usize, crop: Rect, tw: usize, th: usize) -> Vec<u8> {
    let mut out = vec![0u8; tw * th];
    let (cx, cy) = (crop.x * w as f32, crop.y * h as f32);
    let (cw, ch) = (crop.w * w as f32 / tw as f32, crop.h * h as f32 / th as f32);
    for j in 0..th {
        for i in 0..tw {
            // Sixteen points in each square are plenty for something this soft.
            let mut sum = 0u32;
            for k in 0..16 {
                let fx = i as f32 + ((k % 4) as f32 + 0.5) / 4.0;
                let fy = j as f32 + ((k / 4) as f32 + 0.5) / 4.0;
                let x = ((cx + fx * cw) as usize).min(w - 1);
                let y = ((cy + fy * ch) as usize).min(h - 1);
                sum += u32::from(src[y * w + x]);
            }
            out[j * tw + i] = (sum / 16) as u8;
        }
    }
    out
}

fn blur3(src: &[u8], w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0u32;
            for dy in 0..3usize {
                for dx in 0..3usize {
                    let sx = (x + dx).saturating_sub(1).min(w - 1);
                    let sy = (y + dy).saturating_sub(1).min(h - 1);
                    sum += u32::from(src[sy * w + sx]);
                }
            }
            out[y * w + x] = (sum / 9) as u8;
        }
    }
    out
}

const RECONNECTING: &[u8] = include_bytes!("reconnecting.png");

/// The calm "yfph is reconnecting" picture other apps see while a phone is away.
pub fn reconnecting_still(out_size: Size, seq: u64) -> Frame {
    let mut f = Frame::new_blank(out_size.width, out_size.height, seq);
    f.y.fill(28);
    let Ok(words) = image::load_from_memory(RECONNECTING).map(image::DynamicImage::into_luma8)
    else {
        return f;
    };
    let (ow, oh) = (out_size.width as usize, out_size.height as usize);
    let tw = (ow * 5 / 10).max(2) & !1;
    let th = (tw * words.height() as usize / words.width().max(1) as usize).max(2) & !1;
    let mut small = vec![0u8; tw * th];
    scale_plane(
        &Plane {
            data: words.as_raw(),
            w: words.width() as usize,
            h: words.height() as usize,
        },
        Rect {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        },
        &mut small,
        tw,
        (0, 0, tw, th),
    );
    let (x0, y0) = ((ow - tw) / 2, oh.saturating_sub(th) / 2);
    for (j, row) in small.chunks(tw).enumerate() {
        for (px, &a) in f.y[(y0 + j) * ow + x0..].iter_mut().zip(row) {
            *px = 28 + (u16::from(a) * 200 / 255) as u8;
        }
    }
    f
}

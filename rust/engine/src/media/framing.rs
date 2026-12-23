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

/// Rotates and fits `src` into an I420 frame of exact fixed size `out_size`, adding dimmed blurred
/// side pillars when an upright phone feeds a landscape virtual camera.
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

    // Fast path: already exact size, 0 rotation, full frame, no pillarbox.
    if p.rotation == 0
        && !p.pillarbox_blur
        && src.width == out_size.width
        && src.height == out_size.height
        && (p.src_crop.w - 1.0).abs() < 1e-4
        && (p.src_crop.h - 1.0).abs() < 1e-4
        && p.src_crop.x.abs() < 1e-4
        && p.src_crop.y.abs() < 1e-4
    {
        return src.clone();
    }

    let ow = out_size.width as usize;
    let oh = out_size.height as usize;
    let uv_w = ow.div_ceil(2);
    let uv_h = oh.div_ceil(2);
    let mut y_out = vec![24u8; ow * oh];
    let mut u_out = vec![128u8; uv_w * uv_h];
    let mut v_out = vec![128u8; uv_w * uv_h];

    let sample_rot = |rx: f32, ry: f32| -> (u8, u8, u8) {
        let (sx_n, sy_n) = match p.rotation {
            90 => (ry, 1.0 - rx),
            180 => (1.0 - rx, 1.0 - ry),
            270 => (1.0 - ry, rx),
            _ => (rx, ry),
        };
        let sx = ((sx_n * (src.width.saturating_sub(1)) as f32).round() as usize)
            .min(src.width.saturating_sub(1) as usize);
        let sy = ((sy_n * (src.height.saturating_sub(1)) as f32).round() as usize)
            .min(src.height.saturating_sub(1) as usize);
        let sw = src.width as usize;
        let suv_w = sw.div_ceil(2);
        let yv = src.y.get(sy * sw + sx).copied().unwrap_or(16);
        let uv_idx = (sy / 2) * suv_w + (sx / 2);
        let uv = src.u.get(uv_idx).copied().unwrap_or(128);
        let vv = src.v.get(uv_idx).copied().unwrap_or(128);
        (yv, uv, vv)
    };

    // If pillarboxed, first render a dimmed heavily-downsampled background across the full frame.
    if p.pillarbox_blur {
        for oy in 0..oh {
            let ry = (oy as f32 / oh.max(1) as f32).clamp(0.0, 1.0);
            for ox in 0..ow {
                // Sample coarsely every 16 px for soft pillarbox background.
                let qx = ((ox / 16) * 16) as f32 / ow.max(1) as f32;
                let (yv, uv, vv) = sample_rot(qx.clamp(0.0, 1.0), ry);
                y_out[oy * ow + ox] = ((yv as u16) * 6 / 10) as u8;
                if oy.is_multiple_of(2) && ox.is_multiple_of(2) {
                    let idx = (oy / 2) * uv_w + (ox / 2);
                    u_out[idx] = uv;
                    v_out[idx] = vv;
                }
            }
        }
    }

    let dx0 = (p.dst.x.max(0.0) as usize).min(ow);
    let dy0 = (p.dst.y.max(0.0) as usize).min(oh);
    let dw = (p.dst.w.round() as usize).min(ow.saturating_sub(dx0));
    let dh = (p.dst.h.round() as usize).min(oh.saturating_sub(dy0));

    for ly in 0..dh {
        let oy = dy0 + ly;
        let ry = p.src_crop.y + (ly as f32 / dh.max(1) as f32) * p.src_crop.h;
        for lx in 0..dw {
            let ox = dx0 + lx;
            let rx = p.src_crop.x + (lx as f32 / dw.max(1) as f32) * p.src_crop.w;
            let (yv, uv, vv) = sample_rot(rx.clamp(0.0, 1.0), ry.clamp(0.0, 1.0));
            y_out[oy * ow + ox] = yv;
            if oy.is_multiple_of(2) && ox.is_multiple_of(2) {
                let idx = (oy / 2) * uv_w + (ox / 2);
                u_out[idx] = uv;
                v_out[idx] = vv;
            }
        }
    }

    Frame {
        width: out_size.width,
        height: out_size.height,
        y: y_out,
        u: u_out,
        v: v_out,
        seq: src.seq,
        timestamp_us: src.timestamp_us,
    }
}

/// Generates a calm dark-slate "Reconnecting" still I420 frame at `out_size` (pushed at 5 fps
/// when live video has not arrived for 2 seconds, M4).
pub fn reconnecting_still(out_size: Size, seq: u64) -> Frame {
    let w = out_size.width as usize;
    let h = out_size.height as usize;
    let mut y = vec![24u8; w * h];
    let uv_len = w.div_ceil(2) * h.div_ceil(2);
    let u = vec![128u8; uv_len];
    let v = vec![128u8; uv_len];

    // Subtle centered pill emblem so the still frame is visually distinct from dead black.
    let y0 = (h * 45) / 100;
    let y1 = (h * 55) / 100;
    let x0 = (w * 35) / 100;
    let x1 = (w * 65) / 100;
    for row in y0..y1 {
        for col in x0..x1 {
            y[row * w + col] = 76;
        }
    }
    Frame {
        width: out_size.width,
        height: out_size.height,
        y,
        u,
        v,
        seq,
        timestamp_us: 0,
    }
}

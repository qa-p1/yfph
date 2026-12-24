//! A turned square window on a picture, and the way back from it.

use crate::media::frame::Frame;

/// A window with its middle at (`cx`, `cy`), in pixels of the picture, turned by `angle`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub angle: f32,
}

impl View {
    /// The whole picture in a square, with bars where it does not reach.
    pub fn whole(f: &Frame) -> Self {
        let side = f.width.max(f.height) as f32;
        Self {
            cx: f.width as f32 / 2.0,
            cy: f.height as f32 / 2.0,
            w: side,
            h: side,
            angle: 0.0,
        }
    }

    /// From (0..1, 0..1) in the window to pixels of the picture.
    pub fn to_picture(&self, x: f32, y: f32) -> (f32, f32) {
        let (dx, dy) = ((x - 0.5) * self.w, (y - 0.5) * self.h);
        let (s, c) = self.angle.sin_cos();
        (self.cx + dx * c - dy * s, self.cy + dx * s + dy * c)
    }

    /// The window's pixels as numbers from `lo` to `hi`, red green blue. `planes` puts all red ones
    /// first, then green, then blue.
    pub fn numbers(
        &self,
        f: &Frame,
        nw: usize,
        nh: usize,
        (lo, hi): (f32, f32),
        planes: bool,
    ) -> Vec<f32> {
        let (w, h) = (f.width as i32, f.height as i32);
        let uvw = (f.width as usize).div_ceil(2);
        let mut out = vec![lo; nw * nh * 3];
        let scale = (hi - lo) / 255.0;
        let (s, c) = self.angle.sin_cos();
        let (step_x, step_y) = (self.w / nw as f32, self.h / nh as f32);
        for ny in 0..nh {
            let dy = (ny as f32 + 0.5 - nh as f32 / 2.0) * step_y;
            for nx in 0..nw {
                let dx = (nx as f32 + 0.5 - nw as f32 / 2.0) * step_x;
                let px = self.cx + dx * c - dy * s - 0.5;
                let py = self.cy + dx * s + dy * c - 0.5;
                if px < -0.5 || py < -0.5 || px > w as f32 - 0.5 || py > h as f32 - 0.5 {
                    continue;
                }
                let (x0, y0) = (px.floor(), py.floor());
                let (tx, ty) = (px - x0, py - y0);
                let at = |x: i32, y: i32| {
                    let x = x.clamp(0, w - 1) as usize;
                    let y = y.clamp(0, h - 1) as usize;
                    f32::from(f.y[y * w as usize + x])
                };
                let (xi, yi) = (x0 as i32, y0 as i32);
                let top = at(xi, yi) * (1.0 - tx) + at(xi + 1, yi) * tx;
                let low = at(xi, yi + 1) * (1.0 - tx) + at(xi + 1, yi + 1) * tx;
                let y = 1.164 * (top * (1.0 - ty) + low * ty - 16.0);
                let near = (py.round().clamp(0.0, h as f32 - 1.0) as usize / 2) * uvw
                    + px.round().clamp(0.0, w as f32 - 1.0) as usize / 2;
                let u = f32::from(f.u[near]) - 128.0;
                let v = f32::from(f.v[near]) - 128.0;
                let rgb = [y + 1.596 * v, y - 0.392 * u - 0.813 * v, y + 2.017 * u];
                let i = ny * nw + nx;
                for (k, p) in rgb.into_iter().enumerate() {
                    let at = if planes { k * nw * nh + i } else { i * 3 + k };
                    out[at] = lo + p.clamp(0.0, 255.0) * scale;
                }
            }
        }
        out
    }
}

/// How far a line from `from` to `to` is turned away from pointing up.
pub fn off_upright(from: (f32, f32), to: (f32, f32)) -> f32 {
    let a = std::f32::consts::FRAC_PI_2 - (from.1 - to.1).atan2(to.0 - from.0);
    let whole = std::f32::consts::TAU;
    a - whole * ((a + std::f32::consts::PI) / whole).floor()
}

/// Two boxes `(x, y, w, h)` with the same middle convention: how much they are the same one.
pub fn overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> f32 {
    let part = |ac: f32, al: f32, bc: f32, bl: f32| {
        ((ac + al / 2.0).min(bc + bl / 2.0) - (ac - al / 2.0).max(bc - bl / 2.0)).max(0.0)
    };
    let both = part(a.0, a.2, b.0, b.2) * part(a.1, a.3, b.1, b.3);
    both / (a.2 * a.3 + b.2 * b.3 - both).max(1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_and_the_way_back() {
        let v = View {
            cx: 100.0,
            cy: 50.0,
            w: 40.0,
            h: 40.0,
            angle: std::f32::consts::FRAC_PI_2,
        };
        assert_eq!(v.to_picture(0.5, 0.5), (100.0, 50.0));
        let (x, y) = v.to_picture(1.0, 0.5);
        assert!((x - 100.0).abs() < 1e-3 && (y - 70.0).abs() < 1e-3);
        assert!(off_upright((0.0, 10.0), (0.0, 0.0)).abs() < 1e-5);
        assert!((off_upright((0.0, 0.0), (5.0, 0.0)) - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert!((overlap((0.0, 0.0, 2.0, 2.0), (0.0, 0.0, 2.0, 2.0)) - 1.0).abs() < 1e-6);
    }
}

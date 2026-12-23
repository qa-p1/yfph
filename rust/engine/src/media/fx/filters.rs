//! Colours, brightness and warmth of the whole picture; light and smooth skin on the face.

use crate::media::rtc::Frame;

/// Precomputed per-plane 256-entry LUT for Y, U, and V.
pub struct ColorLut {
    pub y: [u8; 256],
    pub u: [u8; 256],
    pub v: [u8; 256],
}

impl ColorLut {
    pub fn build(filter: &str, brightness: f32, warmth: f32) -> Self {
        let mut y_lut = [0u8; 256];
        let mut u_lut = [0u8; 256];
        let mut v_lut = [0u8; 256];

        let b_shift = brightness.clamp(-1.0, 1.0) * 42.0;
        let w_shift = warmth.clamp(-1.0, 1.0) * 18.0;

        let (contrast, sat, u_bias, v_bias) = match filter.trim().to_ascii_lowercase().as_str() {
            "warm" => (1.05f32, 1.08f32, -8.0f32, 10.0f32),
            "cool" => (1.04, 1.05, 10.0, -8.0),
            "cinema" => (1.16, 0.90, 4.0, 5.0),
            "crisp" => (1.14, 1.12, 0.0, 0.0),
            "mono" | "bw" => (1.12, 0.0, 0.0, 0.0),
            "soft" => (0.94, 0.95, -2.0, 3.0),
            "vintage" => (1.02, 0.78, -10.0, 8.0),
            _ => (1.0, 1.0, 0.0, 0.0),
        };

        for i in 0..256 {
            let yf = ((i as f32 - 128.0) * contrast + 128.0 + b_shift).clamp(16.0, 235.0);
            y_lut[i] = yf.round() as u8;

            let uf = ((i as f32 - 128.0) * sat + 128.0 + u_bias - w_shift).clamp(16.0, 240.0);
            u_lut[i] = uf.round() as u8;

            let vf = ((i as f32 - 128.0) * sat + 128.0 + v_bias + w_shift).clamp(16.0, 240.0);
            v_lut[i] = vf.round() as u8;
        }

        Self {
            y: y_lut,
            u: u_lut,
            v: v_lut,
        }
    }

    pub fn apply(&self, frame: &mut Frame) {
        for p in &mut frame.y {
            *p = self.y[*p as usize];
        }
        for p in &mut frame.u {
            *p = self.u[*p as usize];
        }
        for p in &mut frame.v {
            *p = self.v[*p as usize];
        }
    }
}

/// Skin colours, in the two colour planes.
fn is_skin(u: u8, v: u8) -> bool {
    (77..=130).contains(&u) && (131..=178).contains(&v)
}

/// Where a face is, in pixels: middle, half its width and half its height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oval {
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
}

impl Oval {
    /// 1 on the face, softly going to 0 outside.
    fn part(&self, x: f32, y: f32) -> f32 {
        let d = ((x - self.cx) / self.rx).powi(2) + ((y - self.cy) / self.ry).powi(2);
        ((1.6 - d) / 1.0).clamp(0.0, 1.0)
    }

    fn rows(&self, f: &Frame) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let span = |c: f32, r: f32, n: u32| {
            let r = r * 1.3;
            let lo = (c - r).clamp(0.0, n as f32) as usize;
            lo..(c + r).clamp(0.0, n as f32) as usize
        };
        (
            span(self.cx, self.rx, f.width),
            span(self.cy, self.ry, f.height),
        )
    }
}

/// Makes the face lighter, the dark parts more than the bright ones.
pub fn face_light(f: &mut Frame, at: Oval, amount: f32) {
    let (xs, ys) = at.rows(f);
    let w = f.width as usize;
    for y in ys {
        for x in xs.clone() {
            let k = at.part(x as f32, y as f32) * amount.clamp(0.0, 1.0);
            let p = &mut f.y[y * w + x];
            let v = f32::from(*p);
            *p = (v + (235.0 - v) * 0.38 * k * (v / 90.0).min(1.0)).min(235.0) as u8;
        }
    }
}

/// Evens out small steps in the skin of the face and leaves eyes, mouth and hair sharp.
pub fn skin_smooth(f: &mut Frame, at: Oval, amount: f32) {
    let (xs, ys) = at.rows(f);
    let (w, h) = (f.width as i32, f.height as i32);
    let uvw = (f.width as usize).div_ceil(2);
    let step = ((at.rx / 90.0).round() as i32).clamp(1, 4);
    let old = f.y.clone();
    const AROUND: [(i32, i32); 16] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
        (2, 0),
        (-2, 0),
        (0, 2),
        (0, -2),
        (2, 2),
        (-2, 2),
        (2, -2),
        (-2, -2),
    ];
    for y in ys {
        for x in xs.clone() {
            let uv = (y / 2) * uvw + x / 2;
            let k = at.part(x as f32, y as f32) * amount.clamp(0.0, 1.0);
            if k <= 0.0 || !is_skin(f.u[uv], f.v[uv]) {
                continue;
            }
            let here = i32::from(old[y * w as usize + x]);
            let (mut sum, mut n) = (here * 3, 3);
            for (dx, dy) in AROUND {
                let nx = (x as i32 + dx * step).clamp(0, w - 1);
                let ny = (y as i32 + dy * step).clamp(0, h - 1);
                let v = i32::from(old[(ny * w + nx) as usize]);
                if (v - here).abs() < 22 {
                    sum += v;
                    n += 1;
                }
            }
            let even = sum as f32 / n as f32;
            f.y[y * w as usize + x] = (here as f32 + (even - here as f32) * k * 0.9) as u8;
        }
    }
}

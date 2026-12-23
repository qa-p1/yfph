//! Fast 256-entry colour look-up tables (LUTs), brightness, warmth, skin smooth, and face light (M5).

use crate::media::rtc::Frame;

/// Precomputed per-plane 256-entry LUT for Y, U, and V.
pub struct ColorLut {
    pub y: [u8; 256],
    pub u: [u8; 256],
    pub v: [u8; 256],
}

impl ColorLut {
    pub fn build(filter: &str, brightness: f32, warmth: f32, face_light: f32) -> Self {
        let mut y_lut = [0u8; 256];
        let mut u_lut = [0u8; 256];
        let mut v_lut = [0u8; 256];

        let b_shift = brightness.clamp(-1.0, 1.0) * 42.0 + face_light.clamp(0.0, 1.0) * 20.0;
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

/// Applies subtle edge-preserving skin smoothing to luma inside skin-chroma regions.
pub fn apply_skin_smooth(frame: &mut Frame, amount: f32) {
    let strength = amount.clamp(0.0, 1.0);
    if strength <= 0.01 {
        return;
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 3 || h < 3 {
        return;
    }
    let uv_w = w.div_ceil(2);
    let src = frame.y.clone();
    let alpha = (strength * 140.0) as i32;

    for y in 1..(h - 1) {
        let row = y * w;
        let uv_row = (y / 2) * uv_w;
        for x in 1..(w - 1) {
            let u = frame.u[uv_row + (x / 2)];
            let v = frame.v[uv_row + (x / 2)];
            // Classic YCbCr skin-tone chroma box.
            if (77..=127).contains(&u) && (133..=173).contains(&v) {
                let c = src[row + x] as i32;
                let avg = (src[row + x - 1] as i32
                    + src[row + x + 1] as i32
                    + src[row - w + x] as i32
                    + src[row + w + x] as i32)
                    / 4;
                if (c - avg).abs() < 24 {
                    frame.y[row + x] = (c + ((avg - c) * alpha) / 256).clamp(16, 235) as u8;
                }
            }
        }
    }
}

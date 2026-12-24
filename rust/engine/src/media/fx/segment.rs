//! The person's cut-out, steady from picture to picture and fine at the edge.

use std::path::Path;

use crate::media::frame::Frame;
use crate::vision::person::People;

/// How much of each pixel is the person, 0 to 255, for every pixel of the picture.
pub struct Mask {
    pub y: Vec<u8>,
    /// The same for the colour planes, which are half as big.
    pub uv: Vec<u8>,
}

pub struct Segmenter {
    people: People,
    wide: bool,
    calm: Vec<f32>,
}

impl Segmenter {
    pub fn open(models: &Path, f: &Frame) -> Result<Self, String> {
        let wide = f.width * 10 > f.height * 13;
        Ok(Self {
            people: People::open(models, wide)?,
            wide,
            calm: Vec::new(),
        })
    }

    pub fn fits(&self, f: &Frame) -> bool {
        self.wide == (f.width * 10 > f.height * 13)
    }

    /// The cut-out. With `fresh` false the last one is used again, which saves time.
    pub fn segment(&mut self, f: &Frame, fresh: bool) -> Mask {
        let (mw, mh) = self.people.size();
        if fresh || self.calm.len() != mw * mh {
            if let Some(now) = self.people.find(f) {
                if self.calm.len() == now.len() {
                    for (c, n) in self.calm.iter_mut().zip(&now) {
                        // Big changes are motion and count at once, small ones are noise.
                        let k = (0.35 + (n - *c).abs() * 1.6).min(1.0);
                        *c += (n - *c) * k;
                    }
                } else {
                    self.calm = now;
                }
            }
        }
        if self.calm.len() != mw * mh {
            // Nothing is known: everything counts as the person.
            self.calm = vec![1.0; mw * mh];
        }
        let small: Vec<f32> = self
            .calm
            .iter()
            .map(|v| {
                let t = ((v - 0.3) / 0.45).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t) * 255.0
            })
            .collect();
        let (w, h) = (f.width as usize, f.height as usize);
        Mask {
            y: grow(&small, mw, mh, w, h),
            uv: grow(&small, mw, mh, w.div_ceil(2), h.div_ceil(2)),
        }
    }
}

/// Makes a small mask as big as the picture, with soft steps in between.
fn grow(src: &[f32], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    let place = |i: usize, n: usize, s: usize| {
        let p = ((i as f32 + 0.5) * s as f32 / n as f32 - 0.5).clamp(0.0, s as f32 - 1.0);
        let a = p as usize;
        (a, (a + 1).min(s - 1), p - a as f32)
    };
    let xs: Vec<_> = (0..w).map(|x| place(x, w, sw)).collect();
    let mut line = vec![0.0f32; sw];
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let (a, b, t) = place(y, h, sh);
        let (top, low) = (&src[a * sw..(a + 1) * sw], &src[b * sw..(b + 1) * sw]);
        for ((l, p), q) in line.iter_mut().zip(top).zip(low) {
            *l = p + (q - p) * t;
        }
        out.extend(
            xs.iter()
                .map(|&(a, b, t)| (line[a] + (line[b] - line[a]) * t) as u8),
        );
    }
    out
}

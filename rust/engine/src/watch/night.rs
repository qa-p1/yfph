//! Makes a dark room visible.

use crate::media::frame::Frame;

/// Brightens dark pictures and calms their noise. Bright ones stay as they are.
#[derive(Default)]
pub struct Night {
    last: Vec<u8>,
    on: bool,
}

/// Darker than `DARK`, night view goes on; it goes off again above `LIGHT`.
const DARK: u8 = 78;
const LIGHT: u8 = 110;

/// So bright are all but the brightest places, like a window or a lamp.
fn bright(f: &Frame) -> u8 {
    let mut seen = [0u32; 256];
    let step = (f.y.len() / 20_000).max(1);
    for &p in f.y.iter().step_by(step) {
        seen[usize::from(p)] += 1;
    }
    let most = seen.iter().sum::<u32>() * 92 / 100;
    let mut n = 0;
    for (v, c) in seen.iter().enumerate() {
        n += c;
        if n >= most {
            return v as u8;
        }
    }
    255
}

impl Night {
    /// Whether it had to help.
    pub fn see(&mut self, f: &mut Frame) -> bool {
        let b = bright(f);
        self.on = if self.on { b < LIGHT } else { b < DARK };
        if !self.on {
            self.last.clear();
            return false;
        }
        if self.last.len() == f.y.len() {
            for (p, l) in f.y.iter_mut().zip(&mut self.last) {
                // Places that hardly changed take most of the last picture, so the grain goes.
                let d = p.abs_diff(*l);
                let keep = if d < 14 { 3 } else { 0 };
                *p = ((u16::from(*p) + u16::from(*l) * keep) / (1 + keep)) as u8;
                *l = *p;
            }
        } else {
            self.last.clone_from(&f.y);
        }
        let gain = (200.0 / f32::from(b).max(24.0)).clamp(1.0, 6.0);
        let up: Vec<u8> = (0..256)
            .map(|v| {
                let x = v as f32 * gain / 255.0;
                // Lamps stay lamps instead of white holes.
                let y = x * (1.0 + x / 6.0) / (1.0 + x);
                (y * 1.75 * 255.0).min(255.0) as u8
            })
            .collect();
        for p in &mut f.y {
            *p = up[usize::from(*p)];
        }
        let colour = (gain.sqrt() * 0.8).clamp(0.8, 1.6);
        for p in f.u.iter_mut().chain(&mut f.v) {
            let c = (f32::from(*p) - 128.0) * colour + 128.0;
            *p = c.clamp(0.0, 255.0) as u8;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dark_room_becomes_visible_and_a_bright_one_stays() {
        let mut night = Night::default();
        let mut dark = Frame::new_blank(64, 48, 0);
        for (i, p) in dark.y.iter_mut().enumerate() {
            *p = if i % 64 < 32 { 12 } else { 26 };
        }
        assert!(night.see(&mut dark));
        let (a, b) = (dark.y[0], dark.y[40]);
        assert!(a > 45 && b > a + 30, "{a} {b}");

        let mut day = Frame::new_blank(64, 48, 1);
        day.y.fill(130);
        assert!(!Night::default().see(&mut day));
        assert_eq!(day.y[0], 130);
    }
}

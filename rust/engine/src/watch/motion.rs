//! Notices movement, but not a lamp that is switched on.

use crate::media::frame::Frame;

const W: usize = 64;
const H: usize = 36;

/// Something moved, and how much of the picture it takes, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionEvent {
    pub size: f32,
}

/// Feed it about five pictures a second.
///
/// Every place is compared with the places around it, not with a fixed brightness. A lamp changes
/// both, and what is left of it changes the whole picture at once, which a pet does not.
pub struct Motion {
    /// The usual look of each place, and how much it trembles by itself.
    usual: Vec<(f32, f32)>,
    area: Vec<(f32, f32)>,
    inside: Vec<bool>,
    light: f32,
    /// Pictures to wait after a change of light, or at the start.
    settle: u32,
    hits: u32,
    pub dbg: String,
}

impl Default for Motion {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether a point is inside the drawn line.
fn within(area: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut on = false;
    let mut j = area.len() - 1;
    for i in 0..area.len() {
        let ((x1, y1), (x2, y2)) = (area[i], area[j]);
        if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
            on = !on;
        }
        j = i;
    }
    on
}

fn small(f: &Frame) -> Vec<f32> {
    let (w, h) = (f.width as usize, f.height as usize);
    let mut out = Vec::with_capacity(W * H);
    for cy in 0..H {
        let (y0, y1) = (cy * h / H, ((cy + 1) * h / H).max(cy * h / H + 1).min(h));
        for cx in 0..W {
            let (x0, x1) = (cx * w / W, ((cx + 1) * w / W).max(cx * w / W + 1).min(w));
            let (mut sum, mut n) = (0u32, 0u32);
            for y in (y0..y1).step_by(((y1 - y0) / 6).max(1)) {
                for x in (x0..x1).step_by(((x1 - x0) / 6).max(1)) {
                    sum += u32::from(f.y[y * w + x]);
                    n += 1;
                }
            }
            out.push(sum as f32 / n.max(1) as f32);
        }
    }
    out
}

/// How much brighter a place is than those around it.
fn beside(v: &[f32]) -> Vec<f32> {
    let log: Vec<f32> = v.iter().map(|v| (v + 10.0).ln()).collect();
    (0..W * H)
        .map(|i| {
            let (x, y) = (i % W, i / W);
            let (mut sum, mut n) = (0.0, 0.0);
            for yy in y.saturating_sub(3)..=(y + 3).min(H - 1) {
                for xx in x.saturating_sub(3)..=(x + 3).min(W - 1) {
                    sum += log[yy * W + xx];
                    n += 1.0;
                }
            }
            log[i] - sum / n
        })
        .collect()
}

/// The most places that touch each other.
fn largest(on: &[bool]) -> usize {
    let mut seen = vec![false; on.len()];
    let mut most = 0;
    let mut todo = Vec::new();
    for s in 0..on.len() {
        if seen[s] || !on[s] {
            continue;
        }
        seen[s] = true;
        todo.push(s);
        let mut n = 0;
        while let Some(i) = todo.pop() {
            n += 1;
            let (x, y) = (i % W, i / W);
            for yy in y.saturating_sub(1)..=(y + 1).min(H - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(W - 1) {
                    let j = yy * W + xx;
                    if on[j] && !seen[j] {
                        seen[j] = true;
                        todo.push(j);
                    }
                }
            }
        }
        most = most.max(n);
    }
    most
}

impl Motion {
    pub fn new() -> Self {
        Self {
            usual: Vec::new(),
            area: Vec::new(),
            inside: vec![true; W * H],
            light: 0.0,
            settle: 0,
            hits: 0,
            dbg: String::new(),
        }
    }

    /// Only what moves inside this line counts. Points go from 0 to 1. Fewer than three points: the
    /// whole picture.
    pub fn set_area(&mut self, area: &[(f32, f32)]) {
        if self.area == area {
            return;
        }
        self.area = area.to_vec();
        self.inside = (0..W * H)
            .map(|i| {
                let (x, y) = (
                    ((i % W) as f32 + 0.5) / W as f32,
                    ((i / W) as f32 + 0.5) / H as f32,
                );
                area.len() < 3 || within(area, x, y)
            })
            .collect();
        self.hits = 0;
    }

    pub fn feed(&mut self, f: &Frame) -> Option<MotionEvent> {
        if f.width < 16 || f.height < 16 {
            return None;
        }
        let v = small(f);
        let light = v.iter().sum::<f32>() / v.len() as f32 + 10.0;
        let c = beside(&v);
        if self.usual.is_empty() {
            self.usual = c.iter().map(|&c| (c, 0.03)).collect();
            self.light = light;
            self.settle = 5;
            return None;
        }
        let jump = (light / self.light).ln().abs();
        self.light = light;
        let on: Vec<bool> = c
            .iter()
            .zip(&self.usual)
            .map(|(c, (m, d))| (c - m).abs() > (d * 4.0).max(0.09))
            .collect();
        let share = on.iter().filter(|&&b| b).count() as f32 / on.len() as f32;
        self.dbg = format!("jump {jump:.2} share {share:.2} settle {} hits {} largest {}", self.settle, self.hits, largest(&on));
        if jump > 0.18 || share > 0.45 {
            // The light changed, or the phone was moved.
            self.usual = c.iter().map(|&c| (c, 0.05)).collect();
            self.settle = 5;
            self.hits = 0;
            return None;
        }
        for (i, (m, d)) in self.usual.iter_mut().enumerate() {
            let off = c[i] - *m;
            // What moves should not teach how much a place trembles.
            let k = if on[i] { 0.03 } else { 0.08 };
            *m += off * k;
            if !on[i] {
                *d += (off.abs() - *d) * 0.05;
            }
        }
        if self.settle > 0 {
            self.settle -= 1;
            return None;
        }
        let mine: Vec<bool> = on.iter().zip(&self.inside).map(|(a, b)| *a && *b).collect();
        let n = largest(&mine);
        if n >= 5 {
            self.hits += 1;
        } else {
            self.hits = self.hits.saturating_sub(1);
        }
        // One odd picture is no movement.
        if n < 5 || self.hits < 3 {
            return None;
        }
        self.hits = self.hits.min(5);
        Some(MotionEvent {
            size: n as f32 / (W * H) as f32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A room with a chair and a window, noise, and a pet at `pet`. `lamp` lights it from one side.
    fn room(n: u64, pet: Option<(f32, f32)>, lamp: f32) -> Frame {
        let (w, h) = (320usize, 180usize);
        let mut f = Frame::new_blank(w as u32, h as u32, n);
        let mut r = (n as u32 + 7).wrapping_mul(2_654_435_761) | 1;
        for y in 0..h {
            for x in 0..w {
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                let mut p = if v > 0.6 { 70.0 } else { 100.0 };
                if (0.1..0.25).contains(&u) && (0.1..0.45).contains(&v) {
                    p = 150.0;
                }
                if (0.7..0.85).contains(&u) && (0.4..0.8).contains(&v) {
                    p = 45.0;
                }
                if let Some((px, py)) = pet {
                    if ((u - px) / 0.07).powi(2) + ((v - py) / 0.09).powi(2) < 1.0 {
                        p = 180.0;
                    }
                }
                let light = 1.0 + lamp * (1.2 - u);
                f.y[y * w + x] = (p * light + (r % 9) as f32 - 4.0).clamp(0.0, 255.0) as u8;
            }
        }
        f
    }

    fn calm() -> Motion {
        let mut m = Motion::new();
        for n in 0..25 {
            assert_eq!(m.feed(&room(n, None, 0.0)), None, "nothing moves");
        }
        m
    }

    #[test]
    fn a_pet_that_walks_is_seen() {
        let mut m = calm();
        let seen = (0..10)
            .filter(|&n| {
                m.feed(&room(30 + n, Some((0.3 + n as f32 * 0.03, 0.7)), 0.0))
                    .is_some()
            })
            .count();
        assert!(seen >= 6, "{seen}");
    }

    #[test]
    fn a_light_switched_on_is_not_movement() {
        let mut m = calm();
        for n in 0..25 {
            assert_eq!(m.feed(&room(40 + n, None, 0.5)), None, "on, {n}");
        }
        for n in 0..25 {
            assert_eq!(m.feed(&room(80 + n, None, 0.0)), None, "off, {n}");
        }
        // And it still sees afterwards.
        let seen = (0..10).any(|n| {
            m.feed(&room(110 + n, Some((0.3 + n as f32 * 0.03, 0.7)), 0.0))
                .is_some()
        });
        assert!(seen);
    }

    #[test]
    fn what_moves_outside_of_the_area_is_ignored() {
        let mut m = calm();
        m.set_area(&[(0.6, 0.0), (1.0, 0.0), (1.0, 1.0), (0.6, 1.0)]);
        for n in 0..10 {
            let pet = Some((0.2 + n as f32 * 0.02, 0.7));
            assert_eq!(m.feed(&room(30 + n, pet, 0.0)), None);
        }
        let seen = (0..10).any(|n| {
            m.feed(&room(50 + n, Some((0.75 + n as f32 * 0.02, 0.2)), 0.0))
                .is_some()
        });
        assert!(seen);
    }
}

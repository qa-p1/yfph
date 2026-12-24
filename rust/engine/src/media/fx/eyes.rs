//! "Look at the lens": moves the irises a little, for someone who reads from the screen next to it.

use crate::media::frame::Frame;
use crate::vision::face::Face;

/// The two corners, the lids and the five iris points of each eye.
const EYES: [(usize, usize, usize, usize, [usize; 5]); 2] = [
    (33, 133, 159, 145, [468, 469, 470, 471, 472]),
    (362, 263, 386, 374, [473, 474, 475, 476, 477]),
];

/// Moves at most this part of an eye's width: more looks odd.
const MOST: f32 = 0.16;

/// Softly remembers the shift, so the eyes do not tremble.
#[derive(Default)]
pub struct EyeLine {
    now: (f32, f32),
}

impl EyeLine {
    pub fn apply(&mut self, f: &mut Frame, face: Option<&Face>) {
        let Some(face) = face.filter(|f| {
            let t = f.turn();
            f.points.len() == 478 && t.yaw.abs() < 22.0 && t.pitch.abs() < 25.0
        }) else {
            self.now = (0.0, 0.0);
            return;
        };
        let p = |i: usize| (face.points[i][0], face.points[i][1]);
        // Both eyes look the same way: one shift, in eye widths.
        let mut want = (0.0, 0.0);
        let mut open = 1.0f32;
        for (a, b, top, low, iris) in EYES {
            let ((ax, ay), (bx, by)) = (p(a), p(b));
            let wide = (bx - ax).hypot(by - ay).max(1.0);
            let gap = (p(low).1 - p(top).1).max(0.0) / wide;
            open = open.min(((gap - 0.12) / 0.08).clamp(0.0, 1.0));
            let (ix, iy) = p(iris[0]);
            want.0 += ((ax + bx) / 2.0 - ix) / wide / 2.0;
            want.1 += ((ay + by) / 2.0 - 0.03 * wide - iy) / wide / 2.0;
        }
        let far = want.0.hypot(want.1);
        // Someone who really looks away is left alone.
        let keep = open * ((0.42 - far) / 0.12).clamp(0.0, 1.0);
        let short = if far > MOST { MOST / far } else { 1.0 };
        let goal = (want.0 * short * keep, want.1 * short * keep);
        self.now.0 += (goal.0 - self.now.0) * 0.35;
        self.now.1 += (goal.1 - self.now.1) * 0.35;
        if self.now.0.hypot(self.now.1) < 0.01 {
            return;
        }
        for (a, b, _, _, iris) in EYES {
            let ((ax, ay), (bx, by)) = (p(a), p(b));
            let wide = (bx - ax).hypot(by - ay);
            let (cx, cy) = p(iris[0]);
            let r = iris[1..]
                .iter()
                .map(|&i| (p(i).0 - cx).hypot(p(i).1 - cy))
                .fold(0.0, f32::max);
            let by = (self.now.0 * wide, self.now.1 * wide);
            let (w, h) = (f.width as usize, f.height as usize);
            shift(&mut f.y, w, h, (cx, cy), r, by);
            let half = |v: f32| v / 2.0;
            let (w, h) = (w.div_ceil(2), h.div_ceil(2));
            let (c, r, by) = ((half(cx), half(cy)), half(r), (half(by.0), half(by.1)));
            shift(&mut f.u, w, h, c, r, by);
            shift(&mut f.v, w, h, c, r, by);
        }
    }
}

/// Moves what is within `r` of `at` by `by`; the white around it stretches to make room.
fn shift(plane: &mut [u8], w: usize, h: usize, at: (f32, f32), r: f32, by: (f32, f32)) {
    let reach = r * 1.9 + by.0.hypot(by.1);
    if reach < 1.5 {
        return;
    }
    let lo = |c: f32| (c - reach).floor().max(0.0) as usize;
    let hi = |c: f32, n: usize| ((c + reach).ceil().max(0.0) as usize).min(n);
    let (x0, x1, y0, y1) = (lo(at.0), hi(at.0, w), lo(at.1), hi(at.1, h));
    if x1 <= x0 + 1 || y1 <= y0 + 1 {
        return;
    }
    let old: Vec<u8> = (y0..y1)
        .flat_map(|y| plane[y * w + x0..y * w + x1].to_vec())
        .collect();
    let ow = x1 - x0;
    let get = |x: f32, y: f32| {
        let x = (x - x0 as f32).clamp(0.0, (ow - 1) as f32);
        let y = (y - y0 as f32).clamp(0.0, (y1 - y0 - 1) as f32);
        let (a, b) = (x as usize, y as usize);
        let (c, d) = ((a + 1).min(ow - 1), (b + 1).min(y1 - y0 - 1));
        let (tx, ty) = (x - a as f32, y - b as f32);
        let v = |x: usize, y: usize| f32::from(old[y * ow + x]);
        (v(a, b) * (1.0 - tx) + v(c, b) * tx) * (1.0 - ty)
            + (v(a, d) * (1.0 - tx) + v(c, d) * tx) * ty
    };
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f32, y as f32);
            let d = (px - at.0 - by.0).hypot(py - at.1 - by.1);
            let k = 1.0 - ((d - r) / (reach - r)).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            if k > 0.0 {
                plane[y * w + x] = get(px - by.0 * k, py - by.1 * k).round() as u8;
            }
        }
    }
}

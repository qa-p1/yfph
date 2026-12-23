//! Finds a sheet of paper in a picture, and makes a flat, clean page of it.
//!
//! The phone uses it for scans, the computer to show a desk as the webcam. The search works on a
//! small grey picture: the sheet is one bright (or dark) patch with four straight sides. The sides
//! are then found again as lines along the strongest edge, so that a finger or a curled corner does
//! not pull a corner away.

/// Left and down, from 0 to 1 of the picture.
pub type Point = (f32, f32);
/// Top left, top right, bottom right, bottom left.
pub type Quad = [Point; 4];

/// A grey picture, row by row.
#[derive(Clone, Copy)]
pub struct Grey<'a> {
    pub px: &'a [u8],
    pub w: usize,
    pub h: usize,
}

impl Grey<'_> {
    fn at(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.w - 1) as f32);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let p = |x: usize, y: usize| f32::from(self.px[y * self.w + x]);
        (p(x0, y0) * (1.0 - fx) + p(x1, y0) * fx) * (1.0 - fy)
            + (p(x0, y1) * (1.0 - fx) + p(x1, y1) * fx) * fy
    }
}

type P = (f32, f32);

fn cross(o: P, a: P, b: P) -> f32 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn area(q: &[P]) -> f32 {
    let n = q.len();
    (0..n)
        .map(|i| {
            let (a, b) = (q[i], q[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f32>()
        .abs()
        / 2.0
}

fn hull(mut p: Vec<P>) -> Vec<P> {
    p.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let half = |it: &mut dyn Iterator<Item = P>| {
        let mut out: Vec<P> = Vec::new();
        for q in it {
            while out.len() >= 2 && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut low = half(&mut p.iter().copied());
    low.extend(half(&mut p.iter().rev().copied()));
    low
}

/// Takes the points away one after the other whose loss changes the shape least, until four are left.
fn four(mut h: Vec<P>) -> Option<[P; 4]> {
    while h.len() > 4 {
        let n = h.len();
        let (i, _) = (0..n)
            .map(|i| (i, cross(h[(i + n - 1) % n], h[i], h[(i + 1) % n]).abs()))
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        h.remove(i);
    }
    h.try_into().ok()
}

/// From the corner nearest to the top left, with the clock.
fn ordered(mut q: [P; 4]) -> [P; 4] {
    let c = (
        q.iter().map(|p| p.0).sum::<f32>() / 4.0,
        q.iter().map(|p| p.1).sum::<f32>() / 4.0,
    );
    q.sort_by(|a, b| {
        let turn = |p: &P| (p.1 - c.1).atan2(p.0 - c.0);
        turn(a).total_cmp(&turn(b))
    });
    let first = (0..4)
        .min_by(|&a, &b| (q[a].0 + q[a].1).total_cmp(&(q[b].0 + q[b].1)))
        .unwrap_or(0);
    q.rotate_left(first);
    q
}

/// How strongly the picture changes across a side, for each of its points, and where.
fn across(g: &Grey, a: P, b: P, reach: f32) -> Vec<(P, f32)> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let n = (-dy / len, dx / len);
    let steps = (len / 2.0).clamp(12.0, 160.0) as usize;
    (0..steps)
        .filter_map(|i| {
            // The corners themselves are often round or covered.
            let t = 0.06 + 0.88 * i as f32 / (steps - 1) as f32;
            let p = (a.0 + dx * t, a.1 + dy * t);
            let mut best = (0.0f32, 0.0f32);
            let mut s = -reach;
            while s <= reach {
                let q = (p.0 + n.0 * s, p.1 + n.1 * s);
                let d = 1.2;
                let change =
                    (g.at(q.0 + n.0 * d, q.1 + n.1 * d) - g.at(q.0 - n.0 * d, q.1 - n.1 * d)).abs();
                if change > best.1 {
                    best = (s, change);
                }
                s += 0.25;
            }
            (best.1 > 6.0).then_some(((p.0 + n.0 * best.0, p.1 + n.1 * best.0), best.1))
        })
        .collect()
}

/// A line as a point and a direction, through most of the points.
fn line(points: &[(P, f32)], tight: f32) -> Option<(P, P, usize)> {
    if points.len() < 6 {
        return None;
    }
    let off = |o: P, d: P, p: P| ((p.0 - o.0) * d.1 - (p.1 - o.1) * d.0).abs();
    let mut best: Vec<P> = Vec::new();
    let n = points.len();
    // Pairs far from each other. There are few points, so many pairs can be tried.
    for i in (0..n / 2).step_by((n / 40).max(1)) {
        for j in (n / 2..n).step_by((n / 40).max(1)) {
            let (a, b) = (points[i].0, points[j].0);
            let l = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
            if l < 4.0 {
                continue;
            }
            let d = ((b.0 - a.0) / l, (b.1 - a.1) / l);
            let on: Vec<P> = points
                .iter()
                .map(|p| p.0)
                .filter(|&p| off(a, d, p) < tight)
                .collect();
            if on.len() > best.len() {
                best = on;
            }
        }
    }
    if best.len() < 6 {
        return None;
    }
    let m = best.len() as f32;
    let c = (
        best.iter().map(|p| p.0).sum::<f32>() / m,
        best.iter().map(|p| p.1).sum::<f32>() / m,
    );
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for p in &best {
        let (x, y) = (p.0 - c.0, p.1 - c.1);
        xx += x * x;
        xy += x * y;
        yy += y * y;
    }
    let turn = 0.5 * (2.0 * xy).atan2(xx - yy);
    Some((c, (turn.cos(), turn.sin()), best.len()))
}

fn meet(a: (P, P), b: (P, P)) -> Option<P> {
    let ((p, d), (q, e)) = (a, b);
    let det = d.0 * e.1 - d.1 * e.0;
    if det.abs() < 0.2 {
        return None;
    }
    let t = ((q.0 - p.0) * e.1 - (q.1 - p.1) * e.0) / det;
    Some((p.0 + d.0 * t, p.1 + d.1 * t))
}

/// Puts the sides on the strongest edges near them. None when too little of a side is there.
/// The second value says how much of the outline is really an edge, from 0 to 1.
fn sharpen(g: &Grey, q: [P; 4], reach: f32) -> Option<([P; 4], f32)> {
    let mut sides = Vec::with_capacity(4);
    let mut seen = 0.0;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let points = across(g, a, b, reach);
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let steps = (len / 2.0).clamp(12.0, 160.0) as usize;
        let (c, d, n) = line(&points, 1.3)?;
        let share = n as f32 / steps as f32;
        if share < 0.35 {
            return None;
        }
        seen += share / 4.0;
        sides.push((c, d));
    }
    let mut out = [(0.0, 0.0); 4];
    for i in 0..4 {
        out[i] = meet(sides[(i + 3) % 4], sides[i])?;
    }
    Some((out, seen))
}

/// The largest patch of points for which `on` is true, as its outline.
fn patch(on: &[bool], w: usize, h: usize) -> Option<(usize, Vec<P>)> {
    let mut seen = vec![false; on.len()];
    let mut best: (usize, Vec<P>) = (0, Vec::new());
    let mut todo = Vec::new();
    for start in 0..on.len() {
        if seen[start] || !on[start] {
            continue;
        }
        let mut n = 0;
        // The first and last point of each row are enough for the hull.
        let mut rows = vec![(usize::MAX, 0usize); h];
        seen[start] = true;
        todo.push(start);
        while let Some(i) = todo.pop() {
            n += 1;
            let (x, y) = (i % w, i / w);
            rows[y] = (rows[y].0.min(x), rows[y].1.max(x));
            let mut go = |j: usize| {
                if on[j] && !seen[j] {
                    seen[j] = true;
                    todo.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < w {
                go(i + 1);
            }
            if y > 0 {
                go(i - w);
            }
            if y + 1 < h {
                go(i + w);
            }
        }
        if n > best.0 {
            let edge = rows
                .iter()
                .enumerate()
                .filter(|(_, r)| r.0 != usize::MAX)
                .flat_map(|(y, r)| [(r.0 as f32, y as f32), (r.1 as f32, y as f32)])
                .collect();
            best = (n, edge);
        }
    }
    (best.0 > 0).then_some(best)
}

fn soften(g: &Grey) -> Vec<u8> {
    let (w, h) = (g.w, g.h);
    let mut a = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut n) = (0u32, 0u32);
            for yy in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for xx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    sum += u32::from(g.px[yy * w + xx]);
                    n += 1;
                }
            }
            a[y * w + x] = (sum / n) as u8;
        }
    }
    a
}

/// Finds the page. The picture should be small, around 320 points on its long side.
pub fn find_page(g: Grey) -> Option<Quad> {
    let (w, h) = (g.w, g.h);
    if w < 32 || h < 32 || g.px.len() < w * h {
        return None;
    }
    let soft = soften(&g);
    let mut sorted = soft.clone();
    sorted.sort_unstable();
    let all = (w * h) as f32;
    let (fw, fh) = (w as f32, h as f32);
    let mut best: Option<([P; 4], f32)> = None;
    let mut on = vec![false; w * h];
    let mut last = None;
    for part in [0.25f32, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85] {
        // Between two values that are far apart, so that the grain of a table does not matter.
        let k = sorted[(all * part) as usize];
        if last == Some(k) {
            continue;
        }
        last = Some(k);
        for bright in [true, false] {
            for (o, &p) in on.iter_mut().zip(&soft) {
                *o = (p > k) == bright;
            }
            let Some((n, edge)) = patch(&on, w, h) else {
                continue;
            };
            let share = n as f32 / all;
            if !(0.06..0.97).contains(&share) {
                continue;
            }
            let Some(q) = four(hull(edge)) else { continue };
            let full = area(&q);
            if full < all * 0.08 || n as f32 / full < 0.62 {
                continue;
            }
            let q = ordered(q);
            let reach = fw.max(fh) * 0.03;
            let Some((q, seen)) = sharpen(&g, q, reach) else {
                continue;
            };
            if !fits(&q, fw, fh) {
                continue;
            }
            // Much edge counts most, then size.
            let score = seen + 0.35 * (area(&q) / all).min(1.0);
            if best.is_none_or(|(_, s)| score > s) {
                best = Some((q, score));
            }
        }
    }
    let (q, score) = best?;
    if score < 0.62 {
        return None;
    }
    Some(q.map(|p| ((p.0 + 0.5) / fw, (p.1 + 0.5) / fh)))
}

/// Four corners that a sheet could have: no point too far out, no angle too flat.
fn fits(q: &[P; 4], w: f32, h: f32) -> bool {
    let far = 0.12;
    let inside = q.iter().all(|p| {
        p.0 > -w * far && p.0 < w * (1.0 + far) && p.1 > -h * far && p.1 < h * (1.0 + far)
    });
    inside
        && area(q) > w * h * 0.08
        && (0..4).all(|i| {
            let (a, b, c) = (q[(i + 3) % 4], q[i], q[(i + 1) % 4]);
            let (u, v) = ((a.0 - b.0, a.1 - b.1), (c.0 - b.0, c.1 - b.1));
            let l = ((u.0 * u.0 + u.1 * u.1) * (v.0 * v.0 + v.1 * v.1)).sqrt();
            // Between 45 and 135 degrees.
            l > 1.0 && ((u.0 * v.0 + u.1 * v.1) / l).abs() < 0.71 && cross(a, b, c) > 0.0
        })
}

/// Follows a page from picture to picture. When something covers a part of it for a moment, the
/// last shape stays.
#[derive(Default)]
pub struct PageEye {
    last: Option<Quad>,
    lost: u32,
}

/// So many pictures without a page are needed to give it up.
const PATIENCE: u32 = 8;

impl PageEye {
    pub const fn new() -> Self {
        Self {
            last: None,
            lost: 0,
        }
    }

    pub fn look(&mut self, g: Grey) -> Option<Quad> {
        let now = find_page(g);
        let Some(old) = self.last else {
            self.last = now;
            self.lost = 0;
            return now;
        };
        let far = |a: &Quad, b: &Quad| {
            a.iter()
                .zip(b)
                .map(|(p, q)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt())
                .collect::<Vec<_>>()
        };
        match now {
            Some(q) => {
                let d = far(&q, &old);
                let moved = d.iter().filter(|&&d| d > 0.04).count();
                if (1..=2).contains(&moved) && self.lost < PATIENCE {
                    // One corner jumps and the others stay: a hand, not a new page.
                    self.lost += 1;
                    return self.last;
                }
                self.lost = 0;
                // Small shaking is calmed.
                let calm = if moved == 0 { 0.5 } else { 1.0 };
                let mut s = old;
                for (s, q) in s.iter_mut().zip(q) {
                    s.0 += (q.0 - s.0) * calm;
                    s.1 += (q.1 - s.1) * calm;
                }
                self.last = Some(s);
            }
            None => {
                self.lost += 1;
                if self.lost > PATIENCE {
                    self.last = None;
                }
            }
        }
        self.last
    }

    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

/// Takes a place of the flat page to its place in the picture.
#[derive(Debug, Clone, Copy)]
pub struct Warp([f32; 8]);

impl Warp {
    /// For a page whose corners are at `q`. Page and picture both go from 0 to 1.
    pub fn new(q: &Quad) -> Self {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = *q;
        let (dx1, dy1) = (x1 - x2, y1 - y2);
        let (dx2, dy2) = (x3 - x2, y3 - y2);
        let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
        let det = dx1 * dy2 - dx2 * dy1;
        let (g, h) = if det.abs() < 1e-9 {
            (0.0, 0.0)
        } else {
            ((sx * dy2 - dx2 * sy) / det, (dx1 * sy - sx * dy1) / det)
        };
        Self([
            x1 - x0 + g * x1,
            x3 - x0 + h * x3,
            x0,
            y1 - y0 + g * y1,
            y3 - y0 + h * y3,
            y0,
            g,
            h,
        ])
    }

    pub fn at(&self, u: f32, v: f32) -> Point {
        let m = &self.0;
        let w = m[6] * u + m[7] * v + 1.0;
        (
            (m[0] * u + m[1] * v + m[2]) / w,
            (m[3] * u + m[4] * v + m[5]) / w,
        )
    }
}

/// Width divided by height of the real page, from how it looks in a picture of `w` by `h`. Sheets
/// near a usual size get exactly that.
pub fn page_shape(q: &Quad, w: f32, h: f32) -> f32 {
    let p = q.map(|p| (p.0 * w, p.1 * h));
    let len = |a: P, b: P| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
    // The nearer side is the less shortened one.
    let across = len(p[0], p[1]).max(len(p[3], p[2]));
    let down = len(p[0], p[3]).max(len(p[1], p[2]));
    let r = across / down.max(1.0);
    let sheets = [1.0 / std::f32::consts::SQRT_2, 8.5 / 11.0];
    for s in sheets.into_iter().chain(sheets.map(|s| 1.0 / s)) {
        if (r / s - 1.0).abs() < 0.045 {
            return s;
        }
    }
    r.clamp(0.1, 10.0)
}

/// Red, green and blue, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgb {
    pub px: Vec<u8>,
    pub w: usize,
    pub h: usize,
}

/// The page alone, as if seen from straight above. No side is longer than `most`.
pub fn flatten(img: &Rgb, q: &Quad, most: usize) -> Rgb {
    let (iw, ih) = (img.w as f32, img.h as f32);
    let shape = page_shape(q, iw, ih);
    let p = q.map(|p| (p.0 * iw, p.1 * ih));
    let long = (0..4)
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % 4]);
            ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
        })
        .fold(0.0, f32::max)
        .clamp(16.0, most as f32);
    let (w, h) = if shape > 1.0 {
        (long, long / shape)
    } else {
        (long * shape, long)
    };
    let (w, h) = ((w.round() as usize).max(8), (h.round() as usize).max(8));
    let warp = Warp::new(q);
    let mut px = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = warp.at((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let sx = (u * iw - 0.5).clamp(0.0, iw - 1.0);
            let sy = (v * ih - 0.5).clamp(0.0, ih - 1.0);
            let (x0, y0) = (sx as usize, sy as usize);
            let (x1, y1) = ((x0 + 1).min(img.w - 1), (y0 + 1).min(img.h - 1));
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            for c in 0..3 {
                let at = |x: usize, y: usize| f32::from(img.px[(y * img.w + x) * 3 + c]);
                let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
                let low = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
                px.push((top * (1.0 - fy) + low * fy).round() as u8);
            }
        }
    }
    Rgb { px, w, h }
}

/// White paper and dark ink, without shadows: each place is compared with the paper around it.
#[allow(clippy::needless_range_loop)] // the three colours go side by side through several pictures
pub fn clean(img: &mut Rgb) {
    let cell = (img.w.max(img.h) / 48).max(8);
    let (cw, ch) = (img.w.div_ceil(cell), img.h.div_ceil(cell));
    // The paper of a cell is its brightest part, for each colour.
    let mut paper = vec![[0f32; 3]; cw * ch];
    let mut seen = vec![0u32; 256];
    for cy in 0..ch {
        for cx in 0..cw {
            for c in 0..3 {
                seen.fill(0);
                let mut n = 0;
                for y in cy * cell..((cy + 1) * cell).min(img.h) {
                    for x in cx * cell..((cx + 1) * cell).min(img.w) {
                        seen[img.px[(y * img.w + x) * 3 + c] as usize] += 1;
                        n += 1;
                    }
                }
                let mut left = n / 8;
                let mut k = 255;
                while k > 0 && seen[k] <= left {
                    left -= seen[k];
                    k -= 1;
                }
                paper[cy * cw + cx][c] = k as f32;
            }
        }
    }
    // A cell full of ink takes the paper of its brighter neighbours; then all is smoothed.
    for _ in 0..3 {
        let old = paper.clone();
        for cy in 0..ch {
            for cx in 0..cw {
                let mut most = old[cy * cw + cx];
                let mut sum = [0f32; 3];
                let mut n = 0.0;
                for y in cy.saturating_sub(1)..=(cy + 1).min(ch - 1) {
                    for x in cx.saturating_sub(1)..=(cx + 1).min(cw - 1) {
                        for c in 0..3 {
                            most[c] = most[c].max(old[y * cw + x][c]);
                            sum[c] += old[y * cw + x][c];
                        }
                        n += 1.0;
                    }
                }
                let here = &mut paper[cy * cw + cx];
                for c in 0..3 {
                    let mean = sum[c] / n;
                    // Pictures on the page stay as they are: they are dark over many cells.
                    here[c] = if old[cy * cw + cx][c] < mean * 0.8 {
                        most[c]
                    } else {
                        mean.max(old[cy * cw + cx][c])
                    };
                }
            }
        }
    }
    let (w, h) = (img.w, img.h);
    for y in 0..h {
        let gy = ((y as f32 + 0.5) / cell as f32 - 0.5).clamp(0.0, (ch - 1) as f32);
        let (y0, fy) = (gy as usize, gy.fract());
        let y1 = (y0 + 1).min(ch - 1);
        for x in 0..w {
            let gx = ((x as f32 + 0.5) / cell as f32 - 0.5).clamp(0.0, (cw - 1) as f32);
            let (x0, fx) = (gx as usize, gx.fract());
            let x1 = (x0 + 1).min(cw - 1);
            for c in 0..3 {
                let at = |x: usize, y: usize| paper[y * cw + x][c];
                let bg = (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy)
                    + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy;
                let p = &mut img.px[(y * w + x) * 3 + c];
                let v = f32::from(*p) / bg.max(24.0);
                // Nearly white becomes white, and dark a little darker.
                let v = ((v - 0.1) / 0.82).clamp(0.0, 1.0);
                *p = (v * 255.0).round() as u8;
            }
        }
    }
}

/// Reads a photo, takes the page out of it and gives it back as a JPEG with its size. Without
/// corners it looks for them, and takes the whole photo when there are none.
pub fn make(photo: &[u8], corners: Option<Quad>, white: bool) -> Option<(Vec<u8>, usize, usize)> {
    let img = image::load_from_memory(photo).ok()?.into_rgb8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let q = corners.or_else(|| {
        let side = 320.0 / w.max(h) as f32;
        let small = image::imageops::thumbnail(
            &image::DynamicImage::ImageRgb8(img.clone()).into_luma8(),
            ((w as f32 * side) as u32).max(1),
            ((h as f32 * side) as u32).max(1),
        );
        find_page(Grey {
            w: small.width() as usize,
            h: small.height() as usize,
            px: small.as_raw(),
        })
    });
    let img = Rgb {
        px: img.into_raw(),
        w,
        h,
    };
    let mut flat = match q {
        Some(q) => flatten(&img, &q, 2_480),
        None => img,
    };
    if white {
        clean(&mut flat);
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82)
        .encode(
            &flat.px,
            flat.w as u32,
            flat.h as u32,
            image::ExtendedColorType::Rgb8,
        )
        .ok()?;
    Some((out, flat.w, flat.h))
}

/// A PDF with one JPEG on each page. `pages`: the file, and its width and height in points.
pub fn pdf(pages: &[(Vec<u8>, usize, usize)]) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut at = Vec::new();
    let mut put = |out: &mut Vec<u8>, body: &[u8]| {
        at.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", at.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let kids: String = (0..pages.len())
        .map(|i| format!("{} 0 R ", 3 + i * 3))
        .collect();
    put(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    put(
        &mut out,
        format!("<< /Type /Pages /Kids [ {kids}] /Count {} >>", pages.len()).as_bytes(),
    );
    for (i, (jpg, w, h)) in pages.iter().enumerate() {
        // The long side is as long as that of A4, 842 points of a 72nd inch.
        let k = 841.89 / (*w).max(*h).max(1) as f32;
        let (pw, ph) = (*w as f32 * k, *h as f32 * k);
        let me = 3 + i * 3;
        put(
            &mut out,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Contents {} 0 R \
                 /Resources << /XObject << /P {} 0 R >> >> >>",
                me + 1,
                me + 2
            )
            .as_bytes(),
        );
        let draw = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /P Do Q");
        put(
            &mut out,
            format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes(),
        );
        let mut img = format!(
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB \
             /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
            jpg.len()
        )
        .into_bytes();
        img.extend_from_slice(jpg);
        img.extend_from_slice(b"\nendstream");
        put(&mut out, &img);
    }
    let table = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", at.len() + 1).as_bytes());
    for a in &at {
        out.extend_from_slice(format!("{a:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
            at.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up photo: a sheet with writing on a table with grain, light from one side, noise.
    fn photo(q: &Quad, w: usize, h: usize, paper: f32, table: f32, seed: u32) -> Rgb {
        let mut px = vec![0u8; w * h * 3];
        let mut r = seed.wrapping_mul(2_654_435_761) | 1;
        let mut noise = || {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            (r % 1_000) as f32 / 1_000.0 - 0.5
        };
        // Four points in each direction for soft edges.
        let warp = Warp::new(q);
        let inv = invert(&warp);
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.0;
                for s in 0..4 {
                    let (ox, oy) = ((s % 2) as f32 * 0.5 + 0.25, (s / 2) as f32 * 0.5 + 0.25);
                    let (fx, fy) = ((x as f32 + ox) / w as f32, (y as f32 + oy) / h as f32);
                    let (u, v) = inv.at(fx, fy);
                    sum += if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&v) {
                        let ink = (0.12..0.88).contains(&u)
                            && (0.1..0.9).contains(&v)
                            && (v * 24.0).fract() < 0.35
                            && (u * 60.0).fract() < 0.7;
                        if ink {
                            40.0
                        } else {
                            paper
                        }
                    } else {
                        table + ((fx * 9.0 + (fy * 3.0).sin()) * 12.0).sin() * 7.0
                    };
                }
                let light = 0.8 + 0.25 * x as f32 / w as f32;
                let v = (sum / 4.0 * light + noise() * 8.0).clamp(0.0, 255.0);
                px[(y * w + x) * 3..][..3].fill(v as u8);
            }
        }
        Rgb { px, w, h }
    }

    fn invert(w: &Warp) -> Warp {
        let m = &w.0;
        let (a, b, c, d, e, f, g, h) = (m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7]);
        let k = a * e - b * d;
        Warp([
            (e - f * h) / k,
            (c * h - b) / k,
            (b * f - c * e) / k,
            (f * g - d) / k,
            (a - c * g) / k,
            (c * d - a * f) / k,
            (d * h - e * g) / k,
            (b * g - a * h) / k,
        ])
    }

    fn small(img: &Rgb) -> Vec<u8> {
        img.px.chunks_exact(3).map(|p| p[0]).collect()
    }

    fn off(a: &Quad, b: &Quad) -> f32 {
        a.iter()
            .zip(b)
            .map(|(p, q)| (p.0 - q.0).abs().max((p.1 - q.1).abs()))
            .fold(0.0, f32::max)
    }

    const PAGES: [(Quad, f32, f32); 10] = [
        (
            [(0.2, 0.15), (0.8, 0.15), (0.8, 0.85), (0.2, 0.85)],
            235.0,
            90.0,
        ),
        (
            [(0.15, 0.1), (0.73, 0.05), (0.83, 0.85), (0.24, 0.92)],
            235.0,
            110.0,
        ),
        (
            [(0.3, 0.2), (0.75, 0.26), (0.7, 0.8), (0.22, 0.72)],
            225.0,
            70.0,
        ),
        (
            [(0.25, 0.2), (0.75, 0.2), (0.92, 0.88), (0.08, 0.88)],
            240.0,
            120.0,
        ),
        (
            [(0.1, 0.12), (0.88, 0.2), (0.9, 0.78), (0.12, 0.86)],
            230.0,
            60.0,
        ),
        (
            [(0.35, 0.3), (0.7, 0.3), (0.7, 0.68), (0.35, 0.68)],
            240.0,
            100.0,
        ),
        (
            [(0.4, 0.1), (0.9, 0.35), (0.62, 0.9), (0.12, 0.66)],
            235.0,
            85.0,
        ),
        (
            [(0.06, 0.05), (0.94, 0.06), (0.95, 0.94), (0.05, 0.95)],
            235.0,
            95.0,
        ),
        (
            [(0.2, 0.25), (0.82, 0.18), (0.75, 0.8), (0.27, 0.78)],
            200.0,
            130.0,
        ),
        (
            [(0.22, 0.12), (0.78, 0.14), (0.8, 0.9), (0.2, 0.88)],
            120.0,
            215.0,
        ),
    ];

    #[test]
    fn corners_are_right_within_one_percent() {
        for (i, (q, paper, table)) in PAGES.iter().enumerate() {
            let img = photo(q, 240, 320, *paper, *table, i as u32 + 1);
            let g = small(&img);
            let found = find_page(Grey {
                px: &g,
                w: 240,
                h: 320,
            });
            let found = found.unwrap_or_else(|| panic!("page {i} not found"));
            assert!(off(&found, q) < 0.01, "page {i}: {found:?} for {q:?}");
        }
    }

    #[test]
    fn a_table_without_a_page_has_none() {
        for seed in 1..6 {
            let far = [(2.0, 2.0), (3.0, 2.0), (3.0, 3.0), (2.0, 3.0)];
            let g = small(&photo(&far, 240, 320, 235.0, 100.0, seed));
            assert_eq!(
                find_page(Grey {
                    px: &g,
                    w: 240,
                    h: 320
                }),
                None
            );
        }
    }

    #[test]
    fn a_hand_over_one_corner_keeps_the_shape() {
        let q = PAGES[1].0;
        let img = photo(&q, 240, 320, 235.0, 90.0, 3);
        let free = small(&img);
        let mut held = free.clone();
        // A hand from the lower right side.
        for y in 215..300 {
            for x in 150..240 {
                let (dx, dy) = ((x as f32 - 215.0) / 55.0, (y as f32 - 262.0) / 42.0);
                if dx * dx + dy * dy < 1.0 {
                    held[y * 240 + x] = 165;
                }
            }
        }
        let mut eye = PageEye::default();
        let look = |eye: &mut PageEye, px: &[u8]| eye.look(Grey { px, w: 240, h: 320 });
        look(&mut eye, &free);
        for _ in 0..6 {
            let now = look(&mut eye, &held).expect("still there");
            assert!(off(&now, &q) < 0.012, "{now:?}");
        }
        // Taken away for good, it is given up.
        let empty = vec![100u8; 240 * 320];
        let mut last = Some(q);
        for _ in 0..12 {
            last = look(&mut eye, &empty);
        }
        assert_eq!(last, None);
    }

    #[test]
    fn a_page_becomes_flat_white_and_a4() {
        // An A4 sheet seen from below its lower side.
        let q = [(0.3, 0.2), (0.7, 0.2), (0.78, 0.62), (0.22, 0.62)];
        let img = photo(&q, 600, 800, 215.0, 90.0, 9);
        let mut flat = flatten(&img, &q, 1_000);
        assert_eq!(flat.px.len(), flat.w * flat.h * 3);
        clean(&mut flat);
        let at = |x: f32, y: f32| {
            flat.px[((y * flat.h as f32) as usize * flat.w + (x * flat.w as f32) as usize) * 3]
        };
        // The edge of the sheet on both sides is white, although one was darker.
        for y in [0.04, 0.5, 0.96] {
            for x in [0.05, 0.95] {
                assert!(at(x, y) > 235, "{x} {y}: {}", at(x, y));
            }
        }
        let dark = flat.px.iter().filter(|&&p| p < 90).count() as f32 / flat.px.len() as f32;
        assert!((0.05..0.35).contains(&dark), "the writing is there: {dark}");

        let straight = [(0.1, 0.1), (0.8, 0.1), (0.8, 0.843), (0.1, 0.843)];
        assert_eq!(
            page_shape(&straight, 1_000.0, 1_333.0),
            1.0 / std::f32::consts::SQRT_2
        );
    }

    #[test]
    fn a_photo_file_becomes_a_page_file() {
        let q = PAGES[1].0;
        let img = photo(&q, 480, 640, 235.0, 90.0, 5);
        let mut png = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut png, 95)
            .encode(&img.px, 480, 640, image::ExtendedColorType::Rgb8)
            .expect("photo");
        let (jpg, w, h) = make(&png, None, true).expect("page");
        let back = image::load_from_memory(&jpg)
            .expect("a picture")
            .into_rgb8();
        assert_eq!((back.width() as usize, back.height() as usize), (w, h));
        assert!(back.get_pixel(w as u32 / 20, h as u32 / 2)[0] > 235);
        assert!(make(b"no photo", None, true).is_none());
    }

    #[test]
    fn the_pdf_has_all_pages_at_the_right_places() {
        let pages = vec![(vec![1, 2, 3], 707, 1_000), (vec![9; 40], 1_000, 500)];
        let f = pdf(&pages);
        let text = String::from_utf8_lossy(&f);
        assert!(text.starts_with("%PDF-1.4") && text.ends_with("%%EOF\n"));
        assert!(text.contains("/Count 2"));
        assert_eq!(text.matches("/Type /Page ").count(), 2);
        assert!(text.contains("/MediaBox [0 0 841.89 420.95]"));
        // Each entry of the table points at its object.
        let find = |needle: &[u8]| f.windows(needle.len()).position(|w| w == needle);
        let table = find(b"xref\n").expect("table");
        let lines: Vec<&[u8]> = f[table..].split(|&b| b == b'\n').collect();
        for n in 1..=8usize {
            let at: usize = String::from_utf8_lossy(&lines[2 + n][..10])
                .parse()
                .expect("place");
            assert!(f[at..].starts_with(format!("{n} 0 obj").as_bytes()));
        }
    }
}

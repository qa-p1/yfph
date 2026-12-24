//! Marks that tell a device in a photo.

/// Cells of a mark across and down.
pub const CELLS: usize = 6;

type P = (f64, f64);

/// A photo in shades of grey, row by row.
#[derive(Debug, Clone)]
pub struct Photo {
    pub width: usize,
    pub height: usize,
    pub luma: Vec<u8>,
}

/// A mark in a photo. The corners go round from the mark's own top left.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub code: u8,
    pub corners: [P; 4],
}

/// The cells of mark `code` (1 to 31), row by row. `true` is black.
///
/// The edge is white. Of the four inner corners only the top left one is black, which tells the
/// way up. The number is there twice, once turned over.
pub fn cells(code: u8) -> [bool; CELLS * CELLS] {
    let mut out = [false; CELLS * CELLS];
    let mut bits = (0..5)
        .rev()
        .map(|b| code >> b & 1 == 1)
        .chain((0..5).rev().map(|b| code >> b & 1 == 0))
        .chain([true, false]);
    for r in 0..4 {
        for c in 0..4 {
            out[(r + 1) * CELLS + c + 1] = match (r, c) {
                (0, 0) => true,
                (0, 3) | (3, 0) | (3, 3) => false,
                _ => bits.next().unwrap_or_default(),
            };
        }
    }
    out
}

/// Finds all marks. Each number is given once.
pub fn find(photo: &Photo) -> Vec<Found> {
    let mut best: Vec<(f64, Found)> = Vec::new();
    // A dark room and a window need different borders between dark and bright.
    for border in [70, 100, 130, 160, 190, 215, 235] {
        for blob in blobs(photo, border) {
            let Some(q) = corners(&blob) else { continue };
            let Some((clear, f)) = read(photo, q) else {
                continue;
            };
            match best.iter_mut().find(|(_, b)| b.code == f.code) {
                Some(b) if b.0 < clear => *b = (clear, f),
                Some(_) => {}
                None => best.push((clear, f)),
            }
        }
    }
    best.sort_by_key(|(_, f)| f.code);
    best.into_iter().map(|(_, f)| f).collect()
}

/// The outermost points of every bright patch, each row's first and last and each column's.
fn blobs(p: &Photo, border: u8) -> Vec<Vec<P>> {
    let (w, h) = (p.width, p.height);
    if w < 16 || h < 16 || p.luma.len() < w * h {
        return Vec::new();
    }
    let mut seen = vec![false; w * h];
    let mut stack: Vec<u32> = Vec::new();
    let mut out = Vec::new();
    // First and last bright point of the rows and columns of one patch.
    let mut rows = vec![(u32::MAX, 0u32); h];
    let mut cols = vec![(u32::MAX, 0u32); w];
    for start in 0..w * h {
        if seen[start] || p.luma[start] < border {
            continue;
        }
        seen[start] = true;
        stack.push(start as u32);
        let mut count = 0usize;
        let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
        while let Some(i) = stack.pop() {
            let i = i as usize;
            let (x, y) = (i % w, i / w);
            count += 1;
            (l, r, t, b) = (l.min(x), r.max(x), t.min(y), b.max(y));
            rows[y] = (rows[y].0.min(x as u32), rows[y].1.max(x as u32));
            cols[x] = (cols[x].0.min(y as u32), cols[x].1.max(y as u32));
            let mut go = |j: usize| {
                if !seen[j] && p.luma[j] >= border {
                    seen[j] = true;
                    stack.push(j as u32);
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
        // Too small to read, or cut off by the edge of the photo.
        let whole = l > 0 && t > 0 && r + 1 < w && b + 1 < h;
        if whole && count > 120 && r - l > 14 && b - t > 14 {
            let mut edge = Vec::new();
            for (y, e) in rows.iter().enumerate().take(b + 1).skip(t) {
                if e.0 != u32::MAX {
                    edge.push((f64::from(e.0), y as f64 + 0.5));
                    edge.push((f64::from(e.1) + 1.0, y as f64 + 0.5));
                }
            }
            for (x, e) in cols.iter().enumerate().take(r + 1).skip(l) {
                if e.0 != u32::MAX {
                    edge.push((x as f64 + 0.5, f64::from(e.0)));
                    edge.push((x as f64 + 0.5, f64::from(e.1) + 1.0));
                }
            }
            out.push(edge);
        }
        rows[t..=b].fill((u32::MAX, 0));
        cols[l..=r].fill((u32::MAX, 0));
    }
    out
}

/// How far `p` is from the line `a` to `b`. Positive on the right of it.
fn beside(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    ((p.1 - a.1) * dx - (p.0 - a.0) * dy) / dx.hypot(dy).max(1e-9)
}

/// The four corners of a patch, clockwise. `None` when it has another shape.
fn corners(edge: &[P]) -> Option<[P; 4]> {
    let far = |f: &dyn Fn(P) -> f64| edge.iter().copied().max_by(|a, b| f(*a).total_cmp(&f(*b)));
    let n = edge.len() as f64;
    let mid = (
        edge.iter().map(|p| p.0).sum::<f64>() / n,
        edge.iter().map(|p| p.1).sum::<f64>() / n,
    );
    let away = |o: P| move |p: P| (p.0 - o.0).hypot(p.1 - o.1);
    let a = far(&away(mid))?;
    let c = far(&away(a))?;
    let b = far(&|p| -beside(p, a, c))?;
    let d = far(&|p| beside(p, a, c))?;
    let rough = [a, b, c, d];
    let side = |i: usize| (rough[i], rough[(i + 1) % 4]);
    // Straight lines through the points of each side meet more exactly than single points.
    let mut lines = [((0.0, 0.0), (0.0, 0.0)); 4];
    for (i, line) in lines.iter_mut().enumerate() {
        let (from, to) = side(i);
        let long = (to.0 - from.0).hypot(to.1 - from.1);
        if long < 10.0 {
            return None;
        }
        let room = long * 0.03 + 1.5;
        let on: Vec<P> = edge
            .iter()
            .copied()
            .filter(|p| {
                let along =
                    ((p.0 - from.0) * (to.0 - from.0) + (p.1 - from.1) * (to.1 - from.1)) / long;
                beside(*p, from, to).abs() < room && along > long * 0.08 && along < long * 0.92
            })
            .collect();
        // A straight side has points nearly everywhere.
        if (on.len() as f64) < long * 0.5 {
            return None;
        }
        let n = on.len() as f64;
        let m = (
            on.iter().map(|p| p.0).sum::<f64>() / n,
            on.iter().map(|p| p.1).sum::<f64>() / n,
        );
        let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
        for p in &on {
            let (x, y) = (p.0 - m.0, p.1 - m.1);
            xx += x * x;
            xy += x * y;
            yy += y * y;
        }
        let (s, c) = (0.5 * (2.0 * xy).atan2(xx - yy)).sin_cos();
        *line = (m, (c, s));
    }
    let meet = |a: (P, P), b: (P, P)| {
        let cross = a.1 .0 * b.1 .1 - a.1 .1 * b.1 .0;
        if cross.abs() < 0.05 {
            return None;
        }
        let (dx, dy) = (b.0 .0 - a.0 .0, b.0 .1 - a.0 .1);
        let t = (dx * b.1 .1 - dy * b.1 .0) / cross;
        Some((a.0 .0 + a.1 .0 * t, a.0 .1 + a.1 .1 * t))
    };
    Some([
        meet(lines[3], lines[0])?,
        meet(lines[0], lines[1])?,
        meet(lines[1], lines[2])?,
        meet(lines[2], lines[3])?,
    ])
}

/// Reads the cells inside four corners. Also says how clear it was.
fn read(p: &Photo, q: [P; 4]) -> Option<(f64, Found)> {
    let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let pairs: Vec<(P, P)> = square.into_iter().zip(q).collect();
    let map = super::Map::fit(&pairs)?;
    let mut shade = [0.0; CELLS * CELLS];
    for (i, s) in shade.iter_mut().enumerate() {
        let (r, c) = ((i / CELLS) as f64, (i % CELLS) as f64);
        let mut sum = 0.0;
        for y in [0.3, 0.5, 0.7] {
            for x in [0.3, 0.5, 0.7] {
                let at = map.at(((c + x) / CELLS as f64, (r + y) / CELLS as f64));
                let (px, py) = (at.0 as usize, at.1 as usize);
                if at.0 < 0.0 || at.1 < 0.0 || px >= p.width || py >= p.height {
                    return None;
                }
                sum += f64::from(p.luma[py * p.width + px]);
            }
        }
        *s = sum / 9.0;
    }
    let low = shade.iter().copied().fold(f64::MAX, f64::min);
    let high = shade.iter().copied().fold(f64::MIN, f64::max);
    if high - low < 35.0 {
        return None;
    }
    let half = (low + high) / 2.0;
    let clear = shade
        .iter()
        .map(|s| (s - half).abs())
        .fold(f64::MAX, f64::min)
        / (high - low);
    let dark = shade.map(|s| s < half);
    for turn in 0..4 {
        // The mark as it would look with the corner `turn` at the top left.
        let turned: [bool; CELLS * CELLS] = std::array::from_fn(|i| {
            let (mut r, mut c) = (i / CELLS, i % CELLS);
            for _ in 0..turn {
                (r, c) = (c, CELLS - 1 - r);
            }
            dark[r * CELLS + c]
        });
        let code = (0..5).fold(0u8, |n, b| {
            // The first five bits: two in the first inner row, three in the next.
            let at = [(1, 2), (1, 3), (2, 1), (2, 2), (2, 3)][b];
            n << 1 | u8::from(turned[at.0 * CELLS + at.1])
        });
        if code > 0 && turned == cells(code) {
            let mut c = q;
            c.rotate_left(turn);
            return Some((clear, Found { code, corners: c }));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draws marks into a photo with a grey room, a bright window and some noise.
    fn draw(marks: &[(u8, [P; 4])], light: (f64, f64)) -> Photo {
        let (w, h) = (1200usize, 900usize);
        let mut luma = vec![0u8; w * h];
        let square = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let maps: Vec<_> = marks
            .iter()
            .map(|(code, q)| {
                let pairs: Vec<(P, P)> = q.iter().copied().zip(square).collect();
                (cells(*code), super::super::Map::fit(&pairs).unwrap())
            })
            .collect();
        let mut noise = 7u32;
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.0;
                for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let p = (x as f64 + ox, y as f64 + oy);
                    // A window at the top right, brighter than any screen.
                    let mut v = if p.0 > 980.0 && p.1 < 200.0 {
                        250.0
                    } else {
                        light.0
                    };
                    for (cells, m) in &maps {
                        let (u, t) = m.at(p);
                        if (-0.08..1.08).contains(&u) && (-0.08..1.08).contains(&t) {
                            v = 6.0;
                        }
                        if (0.0..1.0).contains(&u) && (0.0..1.0).contains(&t) {
                            let n = CELLS as f64;
                            let at = (t * n) as usize * CELLS + (u * n) as usize;
                            v = if cells[at] { 12.0 } else { light.1 };
                        }
                    }
                    sum += v / 4.0;
                }
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                luma[y * w + x] = (sum + f64::from(noise >> 28) - 8.0).clamp(0.0, 255.0) as u8;
            }
        }
        Photo {
            width: w,
            height: h,
            luma,
        }
    }

    #[test]
    fn every_mark_is_its_own_whichever_way_up() {
        let turn =
            |m: [bool; 36]| -> [bool; 36] { std::array::from_fn(|i| m[(i % 6) * 6 + 5 - i / 6]) };
        let mut all = std::collections::HashSet::new();
        for code in 1..32 {
            let mut m = cells(code);
            for _ in 0..4 {
                assert!(all.insert(m), "{code} looks like another one");
                m = turn(m);
            }
        }
    }

    #[test]
    fn marks_are_found_slanted_turned_and_in_any_light() {
        let marks = [
            (
                1,
                [(100.0, 120.0), (420.0, 90.0), (440.0, 330.0), (90.0, 340.0)],
            ),
            // On its side: its own top left is at the top right.
            (
                2,
                [
                    (700.0, 300.0),
                    (712.0, 520.0),
                    (600.0, 530.0),
                    (590.0, 310.0),
                ],
            ),
            (
                31,
                [
                    (200.0, 600.0),
                    (330.0, 560.0),
                    (390.0, 760.0),
                    (250.0, 800.0),
                ],
            ),
            (
                17,
                [
                    (900.0, 600.0),
                    (960.0, 604.0),
                    (962.0, 700.0),
                    (898.0, 696.0),
                ],
            ),
        ];
        for light in [(20.0, 230.0), (90.0, 170.0), (150.0, 245.0)] {
            let got = find(&draw(&marks, light));
            assert_eq!(
                got.iter().map(|f| f.code).collect::<Vec<_>>(),
                [1, 2, 17, 31],
                "{light:?}"
            );
            for (code, q) in &marks {
                let f = got.iter().find(|f| f.code == *code).unwrap();
                for (a, b) in f.corners.iter().zip(q) {
                    let off = (a.0 - b.0).hypot(a.1 - b.1);
                    assert!(off < 1.5, "{code}: {a:?} is not {b:?}");
                }
            }
        }
    }
}

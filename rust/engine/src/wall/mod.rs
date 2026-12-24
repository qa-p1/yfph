//! The video wall: finds the screens of all devices in one photo and says which part of the
//! picture each of them shows.
//!
//! Every device shows a mark, [`cells`]: a white rectangle with black cells that hold its number
//! and tell which way up it is. [`find`] reads the marks in a photo, [`arrange`] takes the slant of
//! the photo away and puts the devices beside each other, [`Tile::part`] cuts the picture.

pub mod class;
mod marks;

use serde::Serialize;

pub use marks::{cells, find, Found, Photo, CELLS};

type P = (f64, f64);

/// A page that shows a mark, in its own points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Page {
    pub w: f64,
    pub h: f64,
    /// The white rectangle: left, top, width, height.
    pub mark: (f64, f64, f64, f64),
}

/// Where a device's page is on the wall. The wall is 1 wide and 1 high.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tile {
    pub id: String,
    /// Its middle.
    pub x: f64,
    pub y: f64,
    /// Its own width and height, as parts of the wall's width.
    pub w: f64,
    pub h: f64,
    /// Degrees it is turned clockwise.
    pub angle: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Layout {
    /// Width by height of the whole wall.
    pub ratio: f64,
    pub tiles: Vec<Tile>,
}

/// What one device shows: a part of the picture, and how large that part is beside its page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Cut {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The part is this many pages wide and high, around the page's middle, turned by `-angle`.
    pub across: f64,
    pub down: f64,
    pub angle: f64,
}

impl Tile {
    /// The upright box around the tile, half of it, as parts of the wall's width.
    fn half(&self) -> P {
        let (s, c) = self.angle.to_radians().sin_cos();
        (
            (self.w * c.abs() + self.h * s.abs()) / 2.0,
            (self.w * s.abs() + self.h * c.abs()) / 2.0,
        )
    }

    /// Which part of a picture this device shows when the picture fills the wall.
    pub fn part(&self, wall: f64, picture: f64) -> Cut {
        // The picture sticks out at two sides unless it has the shape of the wall.
        let (vw, vh) = if picture > wall {
            (wall / picture, 1.0)
        } else {
            (1.0, picture / wall)
        };
        let (hx, hy) = self.half();
        let hy_wall = hy * wall;
        Cut {
            x: ((self.x - hx) * vw + (1.0 - vw) / 2.0).clamp(0.0, 1.0),
            y: ((self.y - hy_wall) * vh + (1.0 - vh) / 2.0).clamp(0.0, 1.0),
            w: (hx * 2.0 * vw).min(1.0),
            h: (hy_wall * 2.0 * vh).min(1.0),
            across: hx * 2.0 / self.w,
            down: hy * 2.0 / self.h,
            angle: self.angle,
        }
    }
}

/// A projective map of the plane, row by row.
#[derive(Debug, Clone, Copy)]
struct Map([f64; 9]);

impl Map {
    fn at(&self, p: P) -> P {
        let m = &self.0;
        let z = m[6] * p.0 + m[7] * p.1 + m[8];
        (
            (m[0] * p.0 + m[1] * p.1 + m[2]) / z,
            (m[3] * p.0 + m[4] * p.1 + m[5]) / z,
        )
    }

    /// The best map from `a` to `b`, from four pairs or more.
    fn fit(pairs: &[(P, P)]) -> Option<Self> {
        if pairs.len() < 4 {
            return None;
        }
        // Around zero and about one in size, or the numbers get too coarse.
        let norm = |pick: fn(&(P, P)) -> P| {
            let n = pairs.len() as f64;
            let sum = pairs.iter().map(pick);
            let mid = sum.fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
            let far = pairs.iter().map(pick);
            let size = far.map(|p| dist(p, mid)).sum::<f64>() / n;
            (mid, size.max(1e-9))
        };
        let ((am, az), (bm, bz)) = (norm(|p| p.0), norm(|p| p.1));
        let mut ata = [[0.0; 9]; 8];
        for (a, b) in pairs {
            let (x, y) = ((a.0 - am.0) / az, (a.1 - am.1) / az);
            let (u, v) = ((b.0 - bm.0) / bz, (b.1 - bm.1) / bz);
            for (row, to) in [
                ([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y], u),
                ([0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y], v),
            ] {
                for i in 0..8 {
                    for j in 0..8 {
                        ata[i][j] += row[i] * row[j];
                    }
                    ata[i][8] += row[i] * to;
                }
            }
        }
        let h = solve(ata)?;
        let n = Map([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0]);
        let from = Map([
            1.0 / az,
            0.0,
            -am.0 / az,
            0.0,
            1.0 / az,
            -am.1 / az,
            0.0,
            0.0,
            1.0,
        ]);
        let to = Map([bz, 0.0, bm.0, 0.0, bz, bm.1, 0.0, 0.0, 1.0]);
        Some(to.after(&n.after(&from)))
    }

    fn after(&self, first: &Self) -> Self {
        let mut out = [0.0; 9];
        for (i, o) in out.iter_mut().enumerate() {
            let (r, c) = (i / 3, i % 3);
            *o = (0..3).map(|k| self.0[r * 3 + k] * first.0[k * 3 + c]).sum();
        }
        Self(out)
    }
}

fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

#[allow(clippy::needless_range_loop)]
fn solve(mut m: [[f64; 9]; 8]) -> Option<[f64; 8]> {
    for i in 0..8 {
        let best = (i..8).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))?;
        m.swap(i, best);
        if m[i][i].abs() < 1e-12 {
            return None;
        }
        for r in 0..8 {
            if r != i {
                let by = m[r][i] / m[i][i];
                for c in i..9 {
                    m[r][c] -= by * m[i][c];
                }
            }
        }
    }
    Some(std::array::from_fn(|i| m[i][8] / m[i][i]))
}

/// A turn, a size and a place: `z -> a z + b` with complex numbers.
#[derive(Debug, Clone, Copy)]
struct Sit {
    a: P,
    b: P,
}

impl Sit {
    fn at(&self, p: P) -> P {
        (
            self.a.0 * p.0 - self.a.1 * p.1 + self.b.0,
            self.a.1 * p.0 + self.a.0 * p.1 + self.b.1,
        )
    }

    fn size(&self) -> f64 {
        self.a.0.hypot(self.a.1)
    }

    fn fit(from: &[P; 4], to: &[P; 4]) -> Self {
        let mid = |p: &[P; 4]| {
            (
                p.iter().map(|p| p.0).sum::<f64>() / 4.0,
                p.iter().map(|p| p.1).sum::<f64>() / 4.0,
            )
        };
        let (fm, tm) = (mid(from), mid(to));
        let (mut re, mut im, mut all) = (0.0, 0.0, 0.0);
        for (f, t) in from.iter().zip(to) {
            let (x, y) = (f.0 - fm.0, f.1 - fm.1);
            let (u, v) = (t.0 - tm.0, t.1 - tm.1);
            re += x * u + y * v;
            im += x * v - y * u;
            all += x * x + y * y;
        }
        let a = (re / all, im / all);
        Self {
            a,
            b: (
                tm.0 - a.0 * fm.0 + a.1 * fm.1,
                tm.1 - a.1 * fm.0 - a.0 * fm.1,
            ),
        }
    }
}

/// Puts the devices that were found beside each other as they really are. The photo may be taken
/// from the side: the shape of every mark is known, and together they tell the slant.
pub fn arrange(seen: &[(String, Page, Found)]) -> Option<Layout> {
    let marks: Vec<[P; 4]> = seen
        .iter()
        .map(|(_, p, _)| {
            let (x, y, w, h) = p.mark;
            [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
        })
        .collect();
    // The largest one is measured best, so it is the first guess.
    let first = (0..seen.len()).max_by(|&a, &b| {
        let size = |i: usize| dist(seen[i].2.corners[0], seen[i].2.corners[2]);
        size(a).total_cmp(&size(b))
    })?;
    let pairs = |i: usize, to: &[P; 4]| -> Vec<(P, P)> {
        seen[i].2.corners.iter().copied().zip(*to).collect()
    };
    let mut map = Map::fit(&pairs(first, &marks[first]))?;
    let mut sits = Vec::new();
    for _ in 0..60 {
        sits = (0..seen.len())
            .map(|i| Sit::fit(&marks[i], &seen[i].2.corners.map(|c| map.at(c))))
            .collect::<Vec<Sit>>();
        // Keeps the size, which would shrink a little every time.
        let grow = 1.0 / sits[first].size().max(1e-9);
        let all: Vec<(P, P)> = (0..seen.len())
            .flat_map(|i| {
                let to = marks[i].map(|m| {
                    let p = sits[i].at(m);
                    (p.0 * grow, p.1 * grow)
                });
                pairs(i, &to)
            })
            .collect();
        map = Map::fit(&all)?;
    }
    // The photo was held a little crooked. The way most of them stand or lie is straight, and
    // the larger ones count more.
    let quarter = std::f64::consts::FRAC_PI_2;
    let off = |a: f64| a - (a / quarter).round() * quarter;
    let leans: Vec<(f64, f64)> = seen
        .iter()
        .zip(&sits)
        .map(|((_, p, _), t)| (off(t.a.1.atan2(t.a.0)), p.w * p.h * t.size() * t.size()))
        .collect();
    let lean = leans
        .iter()
        .map(|(to, _)| {
            let near = leans
                .iter()
                .map(|(a, size)| (off(a - to), size))
                .filter(|(a, _)| a.abs() < 0.07);
            let (sum, all) = near.fold((0.0, 0.0), |s, (a, size)| (s.0 + a * size, s.1 + size));
            (to + sum / all, all)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0.0, |l| l.0);
    let (ls, lc) = (-lean).sin_cos();
    let straight = |p: P| (p.0 * lc - p.1 * ls, p.0 * ls + p.1 * lc);
    let mut boxes = Vec::new();
    for ((id, page, _), t) in seen.iter().zip(&sits) {
        let mid = straight(t.at((page.w / 2.0, page.h / 2.0)));
        let mut angle = (t.a.1.atan2(t.a.0) - lean).to_degrees();
        // A hand's shake of a degree or two is no angle.
        let near = (angle / 90.0).round() * 90.0;
        if (angle - near).abs() < 2.5 {
            angle = near;
        }
        boxes.push(Tile {
            id: id.clone(),
            x: mid.0,
            y: mid.1,
            w: page.w * t.size(),
            h: page.h * t.size(),
            angle: angle.rem_euclid(360.0),
        });
    }
    Some(frame(boxes))
}

/// Devices nobody has photographed yet: beside each other, equally high.
pub fn in_a_row(pages: &[(String, Page)]) -> Layout {
    let mut x = 0.0;
    let mut tiles = Vec::new();
    for (id, p) in pages {
        let w = p.w / p.h.max(1.0);
        tiles.push(Tile {
            id: id.clone(),
            x: x + w / 2.0,
            y: 0.5,
            w,
            h: 1.0,
            angle: 0.0,
        });
        x += w + 0.04;
    }
    frame(tiles)
}

/// Makes the box around all tiles the wall.
fn frame(mut tiles: Vec<Tile>) -> Layout {
    let (mut l, mut t, mut r, mut b) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for k in &tiles {
        let (hx, hy) = k.half();
        l = l.min(k.x - hx);
        r = r.max(k.x + hx);
        t = t.min(k.y - hy);
        b = b.max(k.y + hy);
    }
    let (w, h) = ((r - l).max(1e-9), (b - t).max(1e-9));
    for k in &mut tiles {
        k.x = (k.x - l) / w;
        k.y = (k.y - t) / h;
        k.w /= w;
        k.h /= w;
    }
    Layout {
        ratio: w / h,
        tiles,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(w: f64, h: f64) -> Page {
        let edge = w.min(h) * 0.1;
        Page {
            w,
            h,
            mark: (edge, edge, w - 2.0 * edge, h - 2.0 * edge),
        }
    }

    /// Real places of devices on a table: middle, width of the page, turn.
    fn table() -> Vec<(String, Page, P, f64, f64)> {
        vec![
            (
                "tablet".into(),
                page(1180.0, 820.0),
                (30.0, 20.0),
                24.0,
                0.0,
            ),
            ("phone".into(), page(390.0, 844.0), (52.0, 22.0), 7.0, 0.0),
            ("old".into(), page(360.0, 640.0), (20.0, 38.0), 6.0, 90.0),
            (
                "tilted".into(),
                page(800.0, 1280.0),
                (42.0, 44.0),
                10.0,
                25.0,
            ),
        ]
    }

    fn corners(p: &Page, mid: P, width: f64, turn: f64) -> [P; 4] {
        let by = width / p.w;
        let (s, c) = turn.to_radians().sin_cos();
        let (x, y, w, h) = p.mark;
        [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|(x, y)| {
            let (x, y) = ((x - p.w / 2.0) * by, (y - p.h / 2.0) * by);
            (mid.0 + x * c - y * s, mid.1 + x * s + y * c)
        })
    }

    #[test]
    fn a_photo_from_the_side_still_tells_where_everything_is() {
        // Taken from the side and from below, and a bit crooked.
        let photo = Map([18.0, 1.5, 100.0, -2.0, 15.0, 160.0, 0.0035, 0.0025, 1.0]);
        let table = table();
        let seen: Vec<_> = table
            .iter()
            .map(|(id, p, mid, w, turn)| {
                let found = Found {
                    code: 1,
                    corners: corners(p, *mid, *w, *turn).map(|c| photo.at(c)),
                };
                (id.clone(), *p, found)
            })
            .collect();
        let l = arrange(&seen).unwrap();
        let get = |id: &str| l.tiles.iter().find(|t| t.id == id).unwrap();
        for (id, _, _, _, turn) in &table {
            assert!(
                (get(id).angle - turn).abs() < 1.5,
                "{id}: {}",
                get(id).angle
            );
        }
        // Real sizes beside each other.
        let ratio = get("phone").w / get("tablet").w;
        assert!((ratio - 7.0 / 24.0).abs() < 0.006, "{ratio}");
        // Real distances: 22 across and 2 down from the tablet to the phone.
        let unit = get("tablet").w / 24.0;
        let dx = (get("phone").x - get("tablet").x) / unit;
        let dy = (get("phone").y - get("tablet").y) / l.ratio / unit;
        assert!(
            (dx - 22.0).abs() < 0.3 && (dy - 2.0).abs() < 0.3,
            "{dx} {dy}"
        );
    }

    #[test]
    fn a_picture_wider_than_the_wall_is_cut_at_both_sides() {
        let l = in_a_row(&[("a".into(), page(100.0, 100.0))]);
        let cut = l.tiles[0].part(l.ratio, 2.0);
        assert!(
            (cut.x - 0.25).abs() < 1e-9 && (cut.w - 0.5).abs() < 1e-9,
            "{cut:?}"
        );
        assert!(cut.y.abs() < 1e-9 && (cut.h - 1.0).abs() < 1e-9);
        assert!((cut.across - 1.0).abs() < 1e-9 && (cut.down - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_device_on_its_side_shows_a_part_with_its_shape() {
        let mut l = in_a_row(&[
            ("a".into(), page(390.0, 844.0)),
            ("b".into(), page(390.0, 844.0)),
        ]);
        l.tiles[1].angle = 90.0;
        let l = frame(l.tiles);
        let c = l.tiles[1].part(l.ratio, 16.0 / 9.0);
        // In points of the picture, the part is as wide as the phone is high.
        let shape = c.w * 16.0 / 9.0 / c.h;
        assert!((shape - 844.0 / 390.0).abs() < 0.01, "{shape}");
        assert!((c.across - 844.0 / 390.0).abs() < 0.01);
        assert!((c.down - 390.0 / 844.0).abs() < 0.01);
    }
}

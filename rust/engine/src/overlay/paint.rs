//! What lies over the screen while somebody presents: a dot, a light, a magnifying glass, a pen.
//!
//! Everything is drawn into one picture as large as the screen, blue, green, red, alpha with the
//! colours already multiplied, which is what all three systems take for a see-through window. Each
//! change says which part is new, so that only that part is drawn and handed over.

use super::words::{Layer, Setter};

/// A box of points: left, top, and right and bottom just outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Area {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Area {
    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn with(self, o: Self) -> Self {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    fn around(x: f32, y: f32, r: f32) -> Self {
        Self {
            x0: (x - r).floor() as i32 - 1,
            y0: (y - r).floor() as i32 - 1,
            x1: (x + r).ceil() as i32 + 2,
            y1: (y + r).ceil() as i32 + 2,
        }
    }

    fn inside(self, w: i32, h: i32) -> Self {
        Self {
            x0: self.x0.clamp(0, w),
            y0: self.y0.clamp(0, h),
            x1: self.x1.clamp(0, w),
            y1: self.y1.clamp(0, h),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Laser,
    Spotlight,
    Lens,
}

/// A still picture of the screen for the magnifying glass, red, green, blue.
pub struct Still {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
}

impl Still {
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let x = (x.max(0.0) as usize).min(self.w.saturating_sub(1));
        let y = (y.max(0.0) as usize).min(self.h.saturating_sub(1));
        let i = (y * self.w + x) * 3;
        match self.rgb.get(i..i + 3) {
            Some(p) => [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])],
            None => [0.0; 3],
        }
    }
}

const RED: [f32; 3] = [255.0, 45.0, 60.0];
const DARK: f32 = 0.66;
const ZOOM: f32 = 2.0;

pub struct Paint {
    w: i32,
    h: i32,
    /// Blue, green, red, alpha, row by row.
    pub px: Vec<u8>,
    /// How much of each point the pen covers.
    ink: Vec<u8>,
    pen: Option<(f32, f32)>,
    now: Option<(Pointer, f32, f32)>,
    still: Option<Still>,
    words: Option<Layer>,
    /// Knows the fonts. Finding them takes a moment, so only when there are words.
    setter: Option<Setter>,
    dirty: Area,
}

impl Paint {
    pub fn new(w: u32, h: u32) -> Self {
        let n = w as usize * h as usize;
        Self {
            w: w as i32,
            h: h as i32,
            px: vec![0; n * 4],
            ink: vec![0; n],
            pen: None,
            now: None,
            still: None,
            words: None,
            setter: None,
            dirty: Area::default(),
        }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    fn all(&self) -> Area {
        Area {
            x0: 0,
            y0: 0,
            x1: self.w,
            y1: self.h,
        }
    }

    fn unit(&self) -> f32 {
        self.w.min(self.h) as f32
    }

    fn reach(&self, p: Pointer) -> f32 {
        match p {
            Pointer::Laser => (self.unit() / 22.0).max(18.0),
            Pointer::Spotlight => self.unit() / 5.0,
            Pointer::Lens => self.unit() / 4.6,
        }
    }

    fn touched(&self) -> Area {
        self.now.map_or(Area::default(), |(p, x, y)| {
            Area::around(x, y, self.reach(p))
        })
    }

    /// Shows a pointer at a place, both from 0 to 1. None takes it away.
    pub fn point(&mut self, to: Option<(Pointer, f32, f32)>) {
        let to = to.map(|(p, x, y)| {
            (
                p,
                x.clamp(0.0, 1.0) * self.w as f32,
                y.clamp(0.0, 1.0) * self.h as f32,
            )
        });
        let light = |n: &Option<(Pointer, f32, f32)>| matches!(n, Some((Pointer::Spotlight, ..)));
        let before = self.touched();
        let whole = light(&self.now) != light(&to);
        self.now = to;
        let after = self.touched();
        self.dirty = self.dirty.with(if whole {
            self.all()
        } else {
            before.with(after)
        });
    }

    pub fn set_still(&mut self, s: Still) {
        self.still = Some(s);
        self.dirty = self.dirty.with(self.touched());
    }

    /// Captions. Two empty texts take them away.
    pub fn set_words(&mut self, old: &str, now: &str) {
        let place = |w: &Option<Layer>| w.as_ref().map_or(Area::default(), |w| w.area);
        let before = place(&self.words);
        let setter = self.setter.get_or_insert_with(Setter::default);
        self.words = setter.set(self.w, self.h, old, now);
        self.dirty = self.dirty.with(before).with(place(&self.words));
    }

    /// Draws a line from the last place to this one. `new` lifts the pen first.
    pub fn draw(&mut self, x: f32, y: f32, new: bool) {
        let to = (
            x.clamp(0.0, 1.0) * self.w as f32,
            y.clamp(0.0, 1.0) * self.h as f32,
        );
        let from = if new { None } else { self.pen }.unwrap_or(to);
        self.pen = Some(to);
        let r = (self.unit() / 260.0).max(2.0);
        let area = Area::around(from.0, from.1, r)
            .with(Area::around(to.0, to.1, r))
            .inside(self.w, self.h);
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = dx * dx + dy * dy;
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let (px, py) = (x as f32 + 0.5 - from.0, y as f32 + 0.5 - from.1);
                let t = if long > 0.0 {
                    ((px * dx + py * dy) / long).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (ex, ey) = (px - dx * t, py - dy * t);
                let a = (r + 0.5 - (ex * ex + ey * ey).sqrt()).clamp(0.0, 1.0);
                let i = (y * self.w + x) as usize;
                self.ink[i] = self.ink[i].max((a * 255.0) as u8);
            }
        }
        self.dirty = self.dirty.with(area);
    }

    pub fn clear_ink(&mut self) {
        self.ink.fill(0);
        self.pen = None;
        self.dirty = self.all();
    }

    /// Nothing is to be seen.
    pub fn is_blank(&self) -> bool {
        self.now.is_none() && self.pen.is_none() && self.words.is_none()
    }

    /// Draws what changed and says where. None when nothing did.
    pub fn render(&mut self) -> Option<Area> {
        let area = std::mem::take(&mut self.dirty).inside(self.w, self.h);
        if area.is_empty() {
            return None;
        }
        let now = self.now;
        let r = now.map_or(0.0, |(p, ..)| self.reach(p));
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let i = (y * self.w + x) as usize;
                // Colour times alpha, and alpha.
                let mut c = [0.0f32; 3];
                let mut a = 0.0f32;
                let mut over = |rgb: [f32; 3], how: f32| {
                    for (c, v) in c.iter_mut().zip(rgb) {
                        *c = v * how + *c * (1.0 - how);
                    }
                    a = how + a * (1.0 - how);
                };
                let far = now.map(|(_, px, py)| {
                    let (dx, dy) = (x as f32 + 0.5 - px, y as f32 + 0.5 - py);
                    (dx * dx + dy * dy).sqrt()
                });
                if let (Some((Pointer::Spotlight, ..)), Some(d)) = (now, far) {
                    let soft = r * 0.08;
                    over([0.0; 3], DARK * ((d - r + soft) / soft).clamp(0.0, 1.0));
                }
                if let Some(w) = &self.words {
                    let c = &w.px[i * 4..i * 4 + 4];
                    let rgb = [f32::from(c[0]), f32::from(c[1]), f32::from(c[2])];
                    over(rgb, f32::from(c[3]) / 255.0);
                }
                let ink = self.ink[i];
                if ink > 0 {
                    over(RED, f32::from(ink) / 255.0);
                }
                match (now, far) {
                    (Some((Pointer::Lens, px, py)), Some(d)) if d < r => {
                        if let Some(s) = &self.still {
                            // The picture may be smaller than the screen.
                            let (sx, sy) = (s.w as f32 / self.w as f32, s.h as f32 / self.h as f32);
                            let near = |v: i32, p: f32| p + (v as f32 + 0.5 - p) / ZOOM;
                            over(s.at(near(x, px) * sx, near(y, py) * sy), (r - d).min(1.0));
                        }
                        let rim = r * 0.03;
                        over(
                            [255.0; 3],
                            (d - (r - rim)).clamp(0.0, 1.0) * (r - d).min(1.0),
                        );
                    }
                    (Some((Pointer::Laser, ..)), Some(d)) if d < r => {
                        let core = r * 0.34;
                        let glow = 1.0 - (d / r);
                        over(RED, glow * glow * 0.65);
                        over(RED, (core - d + 0.5).clamp(0.0, 1.0));
                        over([255.0; 3], (core * 0.45 - d + 0.5).clamp(0.0, 1.0) * 0.85);
                    }
                    _ => {}
                }
                self.px[i * 4] = c[2].round() as u8;
                self.px[i * 4 + 1] = c[1].round() as u8;
                self.px[i * 4 + 2] = c[0].round() as u8;
                self.px[i * 4 + 3] = (a * 255.0).round() as u8;
            }
        }
        Some(area)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: &Paint, x: i32, y: i32) -> [u8; 4] {
        let i = ((y * p.w + x) * 4) as usize;
        [p.px[i], p.px[i + 1], p.px[i + 2], p.px[i + 3]]
    }

    #[test]
    fn a_laser_moves_and_leaves_nothing_behind() {
        let mut p = Paint::new(640, 360);
        p.point(Some((Pointer::Laser, 0.25, 0.5)));
        let a = p.render().expect("drawn");
        assert!(a.x1 - a.x0 < 70, "only around the dot, {a:?}");
        assert_eq!(at(&p, 160, 180)[3], 255);
        assert_eq!(at(&p, 400, 180), [0; 4]);
        p.point(Some((Pointer::Laser, 0.75, 0.5)));
        p.render();
        assert_eq!(at(&p, 160, 180), [0; 4]);
        assert_eq!(at(&p, 480, 180)[3], 255);
        p.point(None);
        p.render();
        assert!(p.px.iter().all(|&b| b == 0));
        assert!(p.render().is_none(), "nothing new");
        assert!(p.is_blank());
    }

    #[test]
    fn the_light_darkens_all_but_its_place() {
        let mut p = Paint::new(640, 360);
        p.point(Some((Pointer::Spotlight, 0.5, 0.5)));
        assert_eq!(p.render(), Some(p.all()));
        assert_eq!(at(&p, 320, 180), [0; 4]);
        let dark = at(&p, 5, 5);
        assert!(dark[3] > 150 && dark[..3] == [0, 0, 0]);
        // From then on only the part around it changes.
        p.point(Some((Pointer::Spotlight, 0.52, 0.5)));
        let a = p.render().expect("drawn");
        assert!(a.x1 - a.x0 < 200);
        assert_eq!(at(&p, 5, 5), dark);
        p.point(None);
        assert_eq!(p.render(), Some(p.all()));
        assert!(p.px.iter().all(|&b| b == 0));
    }

    #[test]
    fn the_glass_shows_twice_as_large() {
        let (w, h) = (320usize, 180usize);
        let mut rgb = vec![0; w * h * 3];
        // White right of the middle.
        for y in 0..h {
            for x in 170..w {
                rgb[(y * w + x) * 3..][..3].fill(255);
            }
        }
        let mut p = Paint::new(320, 180);
        p.set_still(Still { w, h, rgb });
        p.point(Some((Pointer::Lens, 0.5, 0.5)));
        p.render();
        // 10 points from the middle in the picture are 20 on the screen.
        assert_eq!(at(&p, 160 + 18, 90), [0, 0, 0, 255]);
        assert_eq!(at(&p, 160 + 22, 90), [255; 4]);
        assert_eq!(at(&p, 5, 5), [0; 4]);
    }

    #[test]
    fn lines_stay_under_the_pointer_until_they_are_wiped() {
        let mut p = Paint::new(640, 360);
        p.draw(0.1, 0.5, true);
        p.draw(0.9, 0.5, false);
        p.render();
        assert_eq!(at(&p, 320, 180)[3], 255);
        p.draw(0.1, 0.9, true);
        p.render();
        assert_eq!(at(&p, 200, 250), [0; 4], "lifted, so no line between");
        p.point(Some((Pointer::Laser, 0.5, 0.5)));
        p.render();
        p.point(None);
        p.render();
        assert_eq!(at(&p, 320, 180)[3], 255);
        assert!(!p.is_blank());
        p.clear_ink();
        p.render();
        assert!(p.px.iter().all(|&b| b == 0) && p.is_blank());
    }
}

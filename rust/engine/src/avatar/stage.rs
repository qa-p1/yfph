//! Draws an avatar without a graphics card: the points are moved by the bones, and triangles are
//! filled by all processors together. Twice as fine as the picture, so that edges are smooth.

use super::math::{Place, Quat, V3, Y};
use super::rig::{Bone, Pose};
use super::vmc::faces;
use super::vrm::{Clear, How, Model, Picture};

/// A picture with red, green, blue and how much covers the background, already multiplied.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub dots: Vec<[u8; 4]>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            dots: vec![[0; 4]; w * h],
        }
    }
}

/// A corner of a triangle on the picture: place, closeness, and what goes along.
#[derive(Clone, Copy, Default)]
struct Dot {
    x: f32,
    y: f32,
    /// One by the distance: larger is closer.
    near: f32,
    u: f32,
    v: f32,
    light: f32,
}

struct Tri {
    d: [Dot; 3],
    look: usize,
    order: i64,
    at: f32,
}

pub struct Stage {
    model: Model,
    /// How the nodes stand when nobody moves them.
    rest: Vec<Place>,
    top: f32,
    bottom: f32,
    head: f32,
    hips: f32,
    pub threads: usize,
}

impl Stage {
    pub fn new(model: Model) -> Self {
        let rest = worlds(&model, |i| {
            let n = &model.nodes[i];
            Place::new(n.at, n.turn, n.size)
        });
        let height = |b: Bone| model.bones.get(&b).map_or(0.0, |i| rest[*i].at().1);
        let (head, hips) = (height(Bone::Head), height(Bone::Hips));
        let mut s = Self {
            rest,
            top: head + 0.2,
            bottom: 0.0,
            head,
            hips,
            threads: std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 12)),
            model,
        };
        let (mut top, mut bottom) = (f32::MIN, f32::MAX);
        for p in s.points(&Pose::default(), &s.rest.clone()) {
            for (v, _) in p {
                top = top.max(v.1);
                bottom = bottom.min(v.1);
            }
        }
        if top > bottom {
            (s.top, s.bottom) = (top, bottom);
        }
        s
    }

    pub fn name(&self) -> &str {
        &self.model.name
    }

    /// Where every node is in this pose.
    fn posed(&self, pose: &Pose) -> Vec<Place> {
        let m = &self.model;
        let mut turns = vec![Quat::NONE; m.nodes.len()];
        for (b, i) in &m.bones {
            let q = pose.turn(*b);
            turns[*i] = if m.old { Quat(-q.0, q.1, -q.2, q.3) } else { q };
        }
        let mut own: Vec<Quat> = (0..m.nodes.len())
            .map(|i| {
                let n = &m.nodes[i];
                let up = n.parent.map_or(Quat::NONE, |p| self.rest[p].rotation());
                up.back() * turns[i] * up * n.turn
            })
            .collect();
        let place = |own: &[Quat]| {
            worlds(m, |i| {
                let n = &m.nodes[i];
                Place::new(n.at, own[i], n.size)
            })
        };
        let mut aims = false;
        for f in &m.follows {
            let (rest, from) = (m.nodes[f.node].turn, m.nodes[f.source].turn);
            let to = match f.how {
                How::Turn => rest * (from.back() * own[f.source]),
                How::Roll(axis) => {
                    // As the source turned, in the space of this node; without where it points.
                    let q = rest.back() * own[f.source] * from.back() * rest;
                    rest * Quat::between(axis, q.turn(axis)).back() * q
                }
                How::Aim(_) => {
                    aims = true;
                    continue;
                }
            };
            own[f.node] = rest.mix(to, f.weight);
        }
        if aims {
            let now = place(&own);
            for f in &m.follows {
                let How::Aim(axis) = f.how else { continue };
                let n = &m.nodes[f.node];
                let up = n.parent.map_or(Quat::NONE, |p| now[p].rotation());
                let points = (up * n.turn).turn(axis);
                let way = (now[f.source].at() - now[f.node].at()).unit(points);
                let to = up.back() * Quat::between(points, way) * up * n.turn;
                own[f.node] = n.turn.mix(to, f.weight);
            }
        }
        place(&own)
    }

    /// The points and normals of every part, moved by the face and the bones.
    fn points(&self, pose: &Pose, nodes: &[Place]) -> Vec<Vec<(V3, V3)>> {
        let m = &self.model;
        let wants = self.morphs(pose);
        let one = |p: &super::vrm::Part| -> Vec<(V3, V3)> {
            let mut at = p.at.clone();
            for (mesh, morph, much) in &wants {
                if *mesh != p.mesh {
                    continue;
                }
                for (i, v) in p.morphs.get(*morph).map_or(&[][..], Vec::as_slice) {
                    at[*i as usize] = at[*i as usize] + *v * *much;
                }
            }
            let Some(s) = p.skin else {
                let w = nodes[p.node];
                return at
                    .iter()
                    .zip(&p.normal)
                    .map(|(a, n)| (w.point(*a), w.way(*n)))
                    .collect();
            };
            let s = &m.skins[s];
            let all: Vec<Place> = s
                .joints
                .iter()
                .zip(&s.back)
                .map(|(j, b)| nodes[*j] * *b)
                .collect();
            at.iter()
                .enumerate()
                .map(|(i, a)| {
                    let (j, w) = (p.joints[i], p.weights[i]);
                    let mut sum = Place([[0.0; 4]; 3]);
                    for k in 0..4 {
                        if w[k] > 0.0 {
                            let b = &all[usize::from(j[k])].0;
                            for (to, from) in sum.0.iter_mut().flatten().zip(b.iter().flatten()) {
                                *to += from * w[k];
                            }
                        }
                    }
                    (sum.point(*a), sum.way(p.normal[i]))
                })
                .collect()
        };
        std::thread::scope(|s| {
            let jobs: Vec<_> = m.parts.iter().map(|p| s.spawn(|| one(p))).collect();
            jobs.into_iter()
                .map(|j| j.join().unwrap_or_default())
                .collect()
        })
    }

    /// Which parts of the face move how much.
    fn morphs(&self, pose: &Pose) -> Vec<(usize, usize, f32)> {
        let has = &self.model.faces;
        let exact = has.contains_key("jawopen");
        let mut out: Vec<(usize, usize, f32)> = Vec::new();
        let mut add = |name: &str, v: f32| -> bool {
            let Some(b) = has.get(name) else {
                return false;
            };
            if v > 0.003 {
                out.extend(b.iter().map(|(m, i, w)| (*m, *i, w * v)));
            }
            true
        };
        for (i, (n, v)) in faces(pose).into_iter().enumerate() {
            // The simple ones come first, then the 52 exact ones.
            if exact == (i < 8) {
                continue;
            }
            let n = n.to_lowercase();
            let other = match n.as_str() {
                "blink_l" => "blinkleft",
                "blink_r" => "blinkright",
                "a" => "aa",
                "i" => "ih",
                "u" => "ou",
                "e" => "ee",
                "o" => "oh",
                "joy" => "happy",
                _ => "",
            };
            let found = add(&n, v) || (!other.is_empty() && add(other, v));
            if !found && n.starts_with("blink") {
                add("blink", v / 2.0);
            }
        }
        out
    }

    /// Draws the avatar in the middle of a picture this big.
    pub fn draw(&self, pose: &Pose, w: usize, h: usize) -> Canvas {
        let (sw, sh) = (w * 2, h * 2);
        let mut nodes = self.posed(pose);
        if pose.body {
            // Bent legs bring the body down, not the feet up.
            let low = |b: Bone, at: &[Place]| self.model.bones.get(&b).map(|i| at[*i].at().1);
            let feet = |at: &[Place]| {
                let l = low(Bone::LeftFoot, at)?;
                Some(l.min(low(Bone::RightFoot, at)?))
            };
            if let (Some(now), Some(then)) = (feet(&nodes), feet(&self.rest)) {
                for n in &mut nodes {
                    n.0[1][3] += then - now;
                }
            }
        }
        // The camera: the head and shoulders, or everything.
        let unit = (self.head - self.hips).max(0.1);
        let (tall, middle) = if pose.body {
            (
                (self.top - self.bottom) * 1.12,
                (self.top + self.bottom) / 2.0,
            )
        } else {
            let tall = (self.top - self.head) * 1.35 + unit * 0.95;
            (tall, self.top + (self.top - self.head) * 0.2 - tall / 2.0)
        };
        let far = tall / (2.0 * 0.16);
        let scale = sh as f32 / (2.0 * 0.16);
        let aside = pose.lean.0 * unit * 0.12;
        let light = V3(0.35, 0.45, 0.82).unit(Y);
        let turned = |v: V3| {
            if self.model.old {
                V3(-v.0, v.1, -v.2)
            } else {
                v
            }
        };

        let mut tris: Vec<Tri> = Vec::new();
        let points = self.points(pose, &nodes);
        for (p, all) in self.model.parts.iter().zip(&points) {
            let look = &self.model.looks[p.look];
            let dots: Vec<Dot> = all
                .iter()
                .zip(&p.uv)
                .map(|((v, n), uv)| {
                    let (v, n) = (turned(*v), turned(*n));
                    let away = (far - v.2).max(0.05);
                    Dot {
                        x: sw as f32 / 2.0 + (v.0 + aside) / away * scale,
                        y: sh as f32 / 2.0 - (v.1 - middle) / away * scale,
                        near: 1.0 / away,
                        u: uv[0],
                        v: uv[1],
                        light: n.unit(Y).dot(light),
                    }
                })
                .collect();
            for i in p.index.chunks_exact(3) {
                let mut d = [
                    dots[i[0] as usize],
                    dots[i[1] as usize],
                    dots[i[2] as usize],
                ];
                let area =
                    (d[1].x - d[0].x) * (d[2].y - d[0].y) - (d[2].x - d[0].x) * (d[1].y - d[0].y);
                // Seen from the front, the corners go against the clock, which is less than zero
                // where y points down.
                if !area.is_finite() || area.abs() < 1e-4 || (area > 0.0 && !look.both_sides) {
                    continue;
                }
                if area > 0.0 {
                    d.swap(1, 2);
                    for c in &mut d {
                        c.light = -c.light;
                    }
                }
                let (top, low) = (
                    d[0].y.min(d[1].y).min(d[2].y),
                    d[0].y.max(d[1].y).max(d[2].y),
                );
                if low < 0.0 || top > sh as f32 {
                    continue;
                }
                tris.push(Tri {
                    d,
                    look: p.look,
                    order: look.order,
                    at: d.iter().map(|c| c.near).sum(),
                });
            }
        }
        // Clear parts last, the ones further away first.
        let (mut solid, mut clear): (Vec<Tri>, Vec<Tri>) = tris
            .into_iter()
            .partition(|t| self.model.looks[t.look].clear != Clear::Blend);
        solid.sort_by(|a, b| b.at.total_cmp(&a.at));
        clear.sort_by(|a, b| a.order.cmp(&b.order).then(a.at.total_cmp(&b.at)));

        let mut out = Canvas::new(w, h);
        let rows = h.div_ceil(self.threads * 3);
        let bands: Vec<(usize, &mut [[u8; 4]])> =
            out.dots.chunks_mut(rows * w).enumerate().collect();
        let work = std::sync::Mutex::new(bands);
        std::thread::scope(|s| {
            for _ in 0..self.threads {
                s.spawn(|| loop {
                    let next = work.lock().unwrap_or_else(|e| e.into_inner()).pop();
                    let Some((i, band)) = next else { return };
                    let from = i * rows * 2;
                    let tall = band.len() / w * 2;
                    let mut b = Band {
                        w: sw,
                        from,
                        tall,
                        near: vec![0.0; sw * tall],
                        dots: vec![[0; 4]; sw * tall],
                    };
                    for t in solid.iter().chain(&clear) {
                        b.fill(t, &self.model);
                    }
                    b.shrink(band);
                });
            }
        });
        out
    }
}

fn worlds(m: &Model, own: impl Fn(usize) -> Place) -> Vec<Place> {
    let mut out = vec![Place::default(); m.nodes.len()];
    for &i in &m.order {
        let o = own(i);
        out[i] = match m.nodes[i].parent {
            Some(p) => out[p] * o,
            None => o,
        };
    }
    out
}

/// Some rows of the picture, which one processor fills alone.
struct Band {
    w: usize,
    from: usize,
    tall: usize,
    near: Vec<f32>,
    dots: Vec<[u8; 4]>,
}

fn color(p: &Picture, u: f32, v: f32) -> [u8; 4] {
    let x = ((u - u.floor()) * p.w as f32) as usize;
    let y = ((v - v.floor()) * p.h as f32) as usize;
    p.dots[y.min(p.h - 1) * p.w + x.min(p.w - 1)]
}

impl Band {
    fn fill(&mut self, t: &Tri, m: &Model) {
        let [a, b, c] = t.d;
        let (from, to) = (self.from as f32, (self.from + self.tall) as f32);
        let top = a.y.min(b.y).min(c.y).max(from);
        let low = a.y.max(b.y).max(c.y).min(to - 1.0);
        let left = a.x.min(b.x).min(c.x).max(0.0);
        let right = a.x.max(b.x).max(c.x).min(self.w as f32 - 1.0);
        if top > low || left > right {
            return;
        }
        let look = &m.looks[t.look];
        let picture = look.picture.map(|i| &m.pictures[i]);
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        let over = 1.0 / area;
        // How much of each corner is at a point, and how that changes one point further.
        let part = |p: Dot, q: Dot, x: f32, y: f32| {
            ((q.x - p.x) * (y - p.y) - (x - p.x) * (q.y - p.y)) * over
        };
        let (dx0, dx1) = (-(c.y - b.y) * over, -(a.y - c.y) * over);
        let (x0, x1) = (left as usize, right as usize);
        for y in top as usize..=low as usize {
            let py = y as f32 + 0.5;
            let mut k0 = part(b, c, x0 as f32 + 0.5, py);
            let mut k1 = part(c, a, x0 as f32 + 0.5, py);
            let row = (y - self.from) * self.w;
            for x in x0..=x1 {
                let k2 = 1.0 - k0 - k1;
                if k0 >= 0.0 && k1 >= 0.0 && k2 >= 0.0 {
                    let near = a.near * k0 + b.near * k1 + c.near * k2;
                    let i = row + x;
                    if near > self.near[i] {
                        let w = 1.0 / near;
                        let mix = |f: fn(&Dot) -> f32| {
                            (f(&a) * a.near * k0 + f(&b) * b.near * k1 + f(&c) * c.near * k2) * w
                        };
                        let p = picture.map_or([255; 4], |p| color(p, mix(|d| d.u), mix(|d| d.v)));
                        let alpha = f32::from(p[3]) / 255.0 * look.color[3];
                        let there = match look.clear {
                            Clear::Not => 1.0,
                            Clear::Cut(at) => {
                                if alpha >= at {
                                    1.0
                                } else {
                                    0.0
                                }
                            }
                            Clear::Blend => alpha,
                        };
                        if there > 0.004 {
                            // Two tones with a soft line between, like in a drawn film.
                            let l = ((mix(|d| d.light) + 0.05) * 6.0).clamp(0.0, 1.0);
                            let l = l * l * (3.0 - 2.0 * l);
                            let old = self.dots[i];
                            let rgb: [u8; 3] = std::array::from_fn(|k| {
                                let tone = look.shade[k] + (1.0 - look.shade[k]) * l;
                                let v = f32::from(p[k]) * look.color[k] * tone;
                                (v * there + f32::from(old[k]) * (1.0 - there)) as u8
                            });
                            let cover = 255.0 * there + f32::from(old[3]) * (1.0 - there);
                            self.dots[i] = [rgb[0], rgb[1], rgb[2], cover as u8];
                            if there > 0.5 {
                                self.near[i] = near;
                            }
                        }
                    }
                }
                k0 += dx0;
                k1 += dx1;
            }
        }
    }

    /// Four fine points become one.
    fn shrink(&self, to: &mut [[u8; 4]]) {
        let w = self.w / 2;
        for (i, d) in to.iter_mut().enumerate() {
            let (x, y) = (i % w * 2, i / w * 2);
            let at = y * self.w + x;
            for (k, v) in d.iter_mut().enumerate() {
                let sum = [at, at + 1, at + self.w, at + self.w + 1]
                    .iter()
                    .map(|p| u32::from(self.dots[*p][k]))
                    .sum::<u32>();
                *v = (sum / 4) as u8;
            }
        }
    }
}

//! The two avatars that are yfph's own: a fox and a robot, drawn from simple shapes.
//!
//! They are drawn as in the pictures of the design, on a stage 400 wide where the head is around
//! (200, 290). Turning the head moves what is close to the camera more than what is far.

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

use super::math::{V3, X, Z};
use super::rig::{Bone, Pose};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toon {
    Fox,
    Robot,
}

type Rgb = [u8; 3];

const INK: Rgb = [0x1A, 0x14, 0x20];
const NIGHT: Rgb = [0x0E, 0x15, 0x30];
const FUR: Rgb = [0xF2, 0x8C, 0x38];
const DARK_FUR: Rgb = [0x3A, 0x1D, 0x12];
const CREAM: Rgb = [0xFB, 0xF3, 0xE6];
const STEEL: Rgb = [0x46, 0x50, 0x78];
const LIGHT: Rgb = [0x8F, 0xA3, 0xFF];
const TONGUE: Rgb = [0xE8, 0x6A, 0x6A];
const LAMP: Rgb = [0xC5, 0x34, 0x1F];
const WHITE: Rgb = [0xFF; 3];

/// Units of the stage for a metre of the body.
const METRE: f32 = 640.0;
/// How far below the middle of the head the shoulders are.
const NECK: f32 = 470.0;

fn paint(c: Rgb, a: f32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(
        c[0],
        c[1],
        c[2],
        (a.clamp(0.0, 1.0) * 255.0) as u8,
    ));
    p
}

fn blend(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    std::array::from_fn(|i| (f32::from(a[i]) * (1.0 - k) + f32::from(b[i]) * k) as u8)
}

/// The background of an avatar: one colour, and for most of them a lighter disc.
pub fn stage(w: u32, h: u32, robot: bool) -> Option<Pixmap> {
    let mut m = Pixmap::new(w, h)?;
    let [r, g, b] = if robot {
        [0xFF, 0xD1, 0x66]
    } else {
        [0x2C, 0x4B, 0xE8]
    };
    m.fill(Color::from_rgba8(r, g, b, 255));
    if !robot {
        let c = PathBuilder::from_circle(200.0, 300.0, 190.0)?;
        let t = view(w, h, false);
        m.fill_path(
            &c,
            &paint([0x4A, 0x66, 0xF0], 1.0),
            FillRule::Winding,
            t,
            None,
        );
    }
    Some(m)
}

/// From the units of the stage to the picture. A square part in the middle is what a phone shows.
fn view(w: u32, h: u32, body: bool) -> Transform {
    let (w, h) = (w as f32, h as f32);
    let (tall, middle) = if body {
        // From the ears down to the feet.
        (1_270.0, 712.0)
    } else {
        (434.0, 300.0)
    };
    let k = h / tall;
    Transform::from_row(k, 0.0, 0.0, k, w / 2.0 - 200.0 * k, h / 2.0 - middle * k)
}

struct Pen<'a> {
    to: &'a mut Pixmap,
    t: Transform,
}

impl Pen<'_> {
    fn fill(&mut self, p: Option<Path>, c: Rgb, a: f32) {
        if let Some(p) = p {
            self.to
                .fill_path(&p, &paint(c, a), FillRule::Winding, self.t, None);
        }
    }

    fn line(&mut self, p: Option<Path>, c: Rgb, wide: f32, a: f32) {
        let s = Stroke {
            width: wide,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(p) = p {
            self.to.stroke_path(&p, &paint(c, a), &s, self.t, None);
        }
    }

    /// The same pen somewhere else.
    fn moved(&mut self, t: Transform) -> Pen<'_> {
        Pen {
            t: self.t.pre_concat(t),
            to: self.to,
        }
    }
}

fn path(f: impl FnOnce(&mut PathBuilder)) -> Option<Path> {
    let mut b = PathBuilder::new();
    f(&mut b);
    b.finish()
}

fn along(p: &[(f32, f32)]) -> Option<Path> {
    path(|b| {
        for (i, (x, y)) in p.iter().enumerate() {
            if i == 0 {
                b.move_to(*x, *y);
            } else {
                b.line_to(*x, *y);
            }
        }
    })
}

fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Option<Path> {
    PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0)?)
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    path(|b| {
        b.move_to(x + r, y);
        b.line_to(x + w - r, y);
        b.quad_to(x + w, y, x + w, y + r);
        b.line_to(x + w, y + h - r);
        b.quad_to(x + w, y + h, x + w - r, y + h);
        b.line_to(x + r, y + h);
        b.quad_to(x, y + h, x, y + h - r);
        b.line_to(x, y + r);
        b.quad_to(x, y, x + r, y);
        b.close();
    })
}

/// What the face does, from the numbers of the pose.
struct Mood {
    /// Left and right of the avatar, which is right and left in the picture.
    shut: [f32; 2],
    brow: [f32; 2],
    angry: f32,
    open: f32,
    smile: f32,
    round: f32,
    gaze: (f32, f32),
}

impl Mood {
    fn of(p: &Pose) -> Self {
        let m = |n: &str| p.move_of(n);
        let two = |a: &str, b: &str| (m(a) + m(b)) / 2.0;
        // A model never says quite 0 or 1.
        let sharp = |v: f32, from: f32, to: f32| ((v - from) / (to - from)).clamp(0.0, 1.0);
        let inner = m("browInnerUp");
        let smile = sharp(two("mouthSmileLeft", "mouthSmileRight"), 0.1, 0.8);
        Self {
            shut: [
                sharp(m("eyeBlinkLeft"), 0.2, 0.62),
                sharp(m("eyeBlinkRight"), 0.2, 0.62),
            ],
            brow: [
                sharp(m("browOuterUpLeft").max(inner), 0.12, 0.8),
                sharp(m("browOuterUpRight").max(inner), 0.12, 0.8),
            ],
            // A broad smile pulls the brows down too.
            angry: (sharp(two("browDownLeft", "browDownRight"), 0.3, 0.8) - smile).max(0.0),
            open: sharp(m("jawOpen"), 0.04, 0.55),
            smile: smile - sharp(two("mouthFrownLeft", "mouthFrownRight"), 0.15, 0.7),
            round: sharp(m("mouthFunnel").max(m("mouthPucker")), 0.2, 0.8),
            gaze: {
                let e = p.turn(Bone::LeftEye).turn(Z);
                (e.0 * 22.0, -e.1 * 22.0)
            },
        }
    }
}

/// Draws the character on a stage that is already there.
pub fn draw(to: &mut Pixmap, who: Toon, p: &Pose) {
    let t = view(to.width(), to.height(), p.body);
    let mut pen = Pen { to, t };
    let shift = if p.body {
        p.lean.0 * 40.0
    } else {
        p.lean.0 * 26.0
    };
    let mut pen = pen.moved(Transform::from_translate(shift, 0.0));
    let robot = who == Toon::Robot;
    let base = p.place(Bone::Chest, V3(0.0, 0.19, 0.0));
    // A point of the body on the stage.
    let at = |v: V3| {
        (
            200.0 + (v.0 - base.0) * METRE,
            NECK - (v.1 - base.1) * METRE,
        )
    };
    let on = |b: Bone, v: V3| at(p.place(b, v));
    let none = V3::default();

    if p.body {
        legs(&mut pen, robot, &on);
    }
    torso(&mut pen, robot, p, &on);
    let mood = Mood::of(p);
    {
        // The head leans with the shoulders, and rolls around the chin.
        let w = p.world(Bone::Head);
        let up = w.turn(super::math::Y);
        let roll = up.0.atan2(up.1.max(0.2)).to_degrees();
        let lift = if p.body { 0.0 } else { -p.lean.1 * 12.0 };
        let mut head = pen.moved(
            Transform::from_translate(up.0 * 14.0, lift)
                .pre_concat(Transform::from_rotate_at(roll, 200.0, 420.0)),
        );
        let ahead = w.turn(Z);
        let side = (ahead.0 * 52.0, -ahead.1 * 44.0);
        match who {
            Toon::Fox => fox(&mut head, side, &mood),
            Toon::Robot => tin(&mut head, side, &mood),
        }
    }
    for left in [true, false] {
        arm(&mut pen, robot, p, left, &on, none);
    }
}

fn torso(pen: &mut Pen, robot: bool, p: &Pose, on: &dyn Fn(Bone, V3) -> (f32, f32)) {
    let side = |y: f32, x: f32| on(Bone::Chest, V3(x, y, 0.0));
    let (tl, tr) = (side(0.19, -0.13), side(0.19, 0.13));
    if !p.body {
        // The shoulders of the design, turned with the chest.
        let lean = tr.1 - tl.1;
        let t = Transform::from_rotate_at(lean * 0.3, 200.0, 600.0);
        let mut pen = pen.moved(t);
        let body = if robot {
            path(|b| {
                b.move_to(90.0, 640.0);
                b.line_to(90.0, 500.0);
                b.quad_to(90.0, 470.0, 120.0, 470.0);
                b.line_to(280.0, 470.0);
                b.quad_to(310.0, 470.0, 310.0, 500.0);
                b.line_to(310.0, 640.0);
                b.close();
            })
        } else {
            path(|b| {
                b.move_to(66.0, 640.0);
                b.quad_to(80.0, 450.0, 200.0, 440.0);
                b.quad_to(320.0, 450.0, 334.0, 640.0);
                b.close();
            })
        };
        pen.fill(body, if robot { STEEL } else { NIGHT }, 1.0);
        return;
    }
    let (hl, hr) = (
        on(Bone::Hips, V3(-0.12, -0.05, 0.0)),
        on(Bone::Hips, V3(0.12, -0.05, 0.0)),
    );
    let color = if robot { STEEL } else { NIGHT };
    let neck = on(Bone::Chest, V3(0.0, 0.25, 0.0));
    let shape = path(|b| {
        b.move_to(tl.0, tl.1);
        b.quad_to(neck.0, neck.1, tr.0, tr.1);
        b.line_to(hr.0, hr.1);
        b.line_to(hl.0, hl.1);
        b.close();
    });
    pen.fill(shape.clone(), color, 1.0);
    pen.line(shape, color, 44.0, 1.0);
    if robot {
        let c = on(Bone::Chest, V3(0.0, 0.06, 0.0));
        pen.fill(oval(c.0, c.1, 20.0, 20.0), LIGHT, 1.0);
    }
}

fn legs(pen: &mut Pen, robot: bool, on: &dyn Fn(Bone, V3) -> (f32, f32)) {
    if !robot {
        // A tail, white at its end.
        let a = on(Bone::Hips, V3(0.02, 0.0, 0.0));
        let tail = path(|b| {
            b.move_to(a.0, a.1);
            b.cubic_to(
                a.0 + 120.0,
                a.1 + 70.0,
                a.0 + 215.0,
                a.1 + 20.0,
                a.0 + 190.0,
                a.1 - 110.0,
            );
        });
        pen.line(tail, FUR, 62.0, 1.0);
        let end = path(|b| {
            b.move_to(a.0 + 196.0, a.1 - 70.0);
            b.line_to(a.0 + 190.0, a.1 - 112.0);
        });
        pen.line(end, CREAM, 50.0, 1.0);
    }
    let none = V3::default();
    for l in [
        [Bone::LeftUpperLeg, Bone::LeftLowerLeg, Bone::LeftFoot],
        [Bone::RightUpperLeg, Bone::RightLowerLeg, Bone::RightFoot],
    ] {
        let [a, b, c] = l.map(|b| on(b, none));
        let (leg, foot) = if robot { (LIGHT, NIGHT) } else { (NIGHT, FUR) };
        pen.line(along(&[a, b, c]), leg, if robot { 34.0 } else { 52.0 }, 1.0);
        if robot {
            pen.fill(oval(b.0, b.1, 24.0, 24.0), NIGHT, 1.0);
        }
        let toe = on(l[2], V3(0.0, -0.03, 0.12));
        pen.line(
            along(&[(c.0, c.1 + 14.0), (toe.0, c.1 + 18.0)]),
            foot,
            46.0,
            1.0,
        );
    }
}

/// An arm with a hand of five fingers. A hanging arm is as dark as the body.
fn arm(
    pen: &mut Pen,
    robot: bool,
    p: &Pose,
    left: bool,
    on: &dyn Fn(Bone, V3) -> (f32, f32),
    none: V3,
) {
    use Bone as B;
    let (upper, lower, hand) = if left {
        (B::LeftUpperArm, B::LeftLowerArm, B::LeftHand)
    } else {
        (B::RightUpperArm, B::RightLowerArm, B::RightHand)
    };
    let way = if left { 1.0 } else { -1.0 };
    let (a, b, c) = (on(upper, none), on(lower, none), on(hand, none));
    let up = (p.world(lower).turn(X * way).1 + 0.95).clamp(0.0, 1.0);
    if !p.body && up < 0.05 {
        return;
    }
    let (body, tone, skin) = if robot {
        (STEEL, [0x5C, 0x68, 0x96], LIGHT)
    } else {
        (NIGHT, [0x24, 0x31, 0x62], FUR)
    };
    let color = blend(body, tone, up * 2.0);
    pen.line(
        along(&[a, b, c]),
        color,
        if robot { 40.0 } else { 56.0 },
        1.0,
    );
    if robot {
        pen.fill(oval(b.0, b.1, 27.0, 27.0), NIGHT, 1.0);
        pen.fill(oval(c.0, c.1, 23.0, 23.0), NIGHT, 1.0);
    }
    let fingers: &[[Bone; 3]] = if left {
        &[
            [B::LeftThumb1, B::LeftThumb2, B::LeftThumb3],
            [B::LeftIndex1, B::LeftIndex2, B::LeftIndex3],
            [B::LeftMiddle1, B::LeftMiddle2, B::LeftMiddle3],
            [B::LeftRing1, B::LeftRing2, B::LeftRing3],
            [B::LeftLittle1, B::LeftLittle2, B::LeftLittle3],
        ]
    } else {
        &[
            [B::RightThumb1, B::RightThumb2, B::RightThumb3],
            [B::RightIndex1, B::RightIndex2, B::RightIndex3],
            [B::RightMiddle1, B::RightMiddle2, B::RightMiddle3],
            [B::RightRing1, B::RightRing2, B::RightRing3],
            [B::RightLittle1, B::RightLittle2, B::RightLittle3],
        ]
    };
    // Hands are a little larger than life, or nobody would see the fingers.
    let grow = |q: (f32, f32)| (c.0 + (q.0 - c.0) * 1.35, c.1 + (q.1 - c.1) * 1.35);
    let mut palm = vec![c];
    let mut lines = Vec::new();
    for (i, f) in fingers.iter().enumerate() {
        let mut l: Vec<(f32, f32)> = f.iter().map(|b| grow(on(*b, none))).collect();
        l.push(grow(on(f[2], V3(0.022 * way, 0.0, 0.0))));
        if i > 0 {
            palm.push(l[0]);
        }
        lines.push(l);
    }
    let shade = blend(skin, INK, 0.22);
    let shape = path(|b| {
        b.move_to(palm[0].0, palm[0].1);
        for q in &palm[1..] {
            b.line_to(q.0, q.1);
        }
        b.close();
    });
    // Dark edges first, so that fingers in front of each other can be told apart.
    let wide = if robot { 13.0 } else { 17.0 };
    pen.line(shape.clone(), shade, 27.0, 1.0);
    for l in &lines {
        pen.line(along(l), shade, wide + 5.0, 1.0);
    }
    pen.fill(shape.clone(), skin, 1.0);
    pen.line(shape, skin, 22.0, 1.0);
    for l in &lines {
        pen.line(along(l), skin, wide, 1.0);
    }
}

fn eye(pen: &mut Pen, x: f32, y: f32, shut: f32, r: f32, shine: Option<(f32, f32)>, c: Rgb) {
    if shut > 0.8 {
        let lid = path(|b| {
            b.move_to(x - r, y);
            b.quad_to(x, y + r * 0.75, x + r, y);
        });
        pen.line(lid, c, 5.0, 1.0);
        return;
    }
    pen.fill(oval(x, y, r, r * (1.0 - shut * 0.8)), c, 1.0);
    if let Some((dx, dy)) = shine.filter(|_| shut < 0.5) {
        pen.fill(oval(x + 5.0 + dx, y - 6.0 + dy, 5.0, 5.0), WHITE, 1.0);
    }
}

fn brow(pen: &mut Pen, x: f32, y: f32, m: &Mood, i: usize, c: Rgb) {
    let seen = m.brow[i].max(m.angry);
    if seen < 0.05 {
        return;
    }
    let way = if i == 0 { 1.0 } else { -1.0 };
    let y = y - 24.0 - m.brow[i] * 13.0 + m.angry * 5.0;
    // Angry brows go down to the nose.
    let (inner, outer) = (m.angry * 8.0, -m.angry * 5.0);
    let p = path(|b| {
        b.move_to(x - 17.0 * way, y + inner);
        b.quad_to(x, y - 8.0 * (1.0 - m.angry), x + 17.0 * way, y + outer);
    });
    pen.line(p, c, 6.0, seen * 1.6);
}

fn fox(pen: &mut Pen, side: (f32, f32), m: &Mood) {
    let (dx, dy) = side;
    // The far half of a turned head is narrower.
    let edge = |x: f32| x + dx * 0.18 * (1.0 - ((x - 200.0) / 108.0).abs() * 0.4);
    let jaw = m.open * 15.0;
    let lift = (m.brow[0] + m.brow[1]) * 4.0 - m.angry * 6.0;
    let head = path(|b| {
        b.move_to(92.0 - dx * 0.1, 130.0 - lift - dy * 0.3);
        b.line_to(edge(160.0), 200.0);
        b.line_to(edge(240.0), 200.0);
        b.line_to(308.0 - dx * 0.1, 130.0 - lift - dy * 0.3);
        b.quad_to(322.0, 250.0, edge(300.0), 320.0);
        b.quad_to(
            260.0 + dx * 0.3,
            420.0 + jaw,
            200.0 + dx * 0.4,
            420.0 + jaw + dy * 0.2,
        );
        b.quad_to(140.0 + dx * 0.3, 420.0 + jaw, edge(100.0), 320.0);
        b.quad_to(78.0, 250.0, 92.0 - dx * 0.1, 130.0 - lift - dy * 0.3);
        b.close();
    });
    pen.fill(head, FUR, 1.0);
    let ear = |s: f32| {
        path(|b| {
            let x = |v: f32| 200.0 + v * s - dx * 0.06;
            b.move_to(x(-92.0), 160.0 - lift - dy * 0.3);
            b.line_to(x(-50.0), 200.0);
            b.line_to(x(-88.0), 236.0);
            b.close();
        })
    };
    pen.fill(ear(1.0), DARK_FUR, 1.0);
    pen.fill(ear(-1.0), DARK_FUR, 1.0);
    let (mx, my) = (dx * 0.62, dy * 0.6);
    let face = path(|b| {
        b.move_to(edge(104.0), 300.0 + dy * 0.2);
        b.quad_to(150.0 + mx, 290.0 + my, 200.0 + mx, 350.0 + my);
        b.quad_to(250.0 + mx, 290.0 + my, edge(296.0), 300.0 + dy * 0.2);
        b.quad_to(
            262.0 + dx * 0.3,
            418.0 + jaw,
            200.0 + dx * 0.4,
            418.0 + jaw + dy * 0.2,
        );
        b.quad_to(138.0 + dx * 0.3, 418.0 + jaw, edge(104.0), 300.0 + dy * 0.2);
        b.close();
    });
    pen.fill(face, CREAM, 1.0);
    for (i, x) in [(0, 248.0), (1, 152.0)] {
        let (x, y) = (x + dx * 0.55, 274.0 + dy * 0.55);
        eye(pen, x, y, m.shut[i], 15.0, Some(m.gaze), INK);
        brow(pen, x, y, m, i, DARK_FUR);
    }
    let (nx, ny) = (200.0 + dx * 0.95, dy * 0.9);
    // The mouth, then the nose over it.
    let y = 374.0 + ny;
    let wide = 32.0 + m.smile * 8.0 - m.round * 14.0;
    if m.open > 0.12 {
        let deep = m.open * (26.0 + m.round * 6.0);
        let hole = path(|b| {
            b.move_to(nx - wide * 0.72, y + 5.0);
            b.quad_to(nx, y - 2.0, nx + wide * 0.72, y + 5.0);
            b.quad_to(nx + wide * 0.6, y + 5.0 + deep, nx, y + 6.0 + deep);
            b.quad_to(nx - wide * 0.6, y + 5.0 + deep, nx - wide * 0.72, y + 5.0);
            b.close();
        });
        pen.fill(hole, INK, 1.0);
        if deep > 10.0 {
            pen.fill(
                oval(nx, y + deep - 1.0, wide * 0.32, deep * 0.24),
                TONGUE,
                1.0,
            );
        }
    }
    let end = 4.0 - m.smile * 5.0;
    let mid = 18.0 + m.smile * 3.0;
    let lips = path(|b| {
        b.move_to(nx, 364.0 + ny);
        b.line_to(nx, y);
        b.quad_to(nx - wide / 2.0, y + mid, nx - wide, y + end);
        b.move_to(nx, y);
        b.quad_to(nx + wide / 2.0, y + mid, nx + wide, y + end);
    });
    pen.line(lips, INK, 5.0, 1.0);
    let nose = path(|b| {
        b.move_to(nx - 16.0, 344.0 + ny);
        b.line_to(nx + 16.0, 344.0 + ny);
        b.line_to(nx, 364.0 + ny);
        b.close();
    });
    pen.fill(nose.clone(), INK, 1.0);
    pen.line(nose, INK, 3.0, 1.0);
}

fn tin(pen: &mut Pen, side: (f32, f32), m: &Mood) {
    let (dx, dy) = side;
    let back = -dx * 0.25;
    pen.line(
        along(&[(200.0 + back, 200.0), (200.0 + back * 1.6, 140.0)]),
        NIGHT,
        12.0,
        1.0,
    );
    let glow = blend(LAMP, [0xFF, 0x7A, 0x5C], m.open);
    pen.fill(oval(200.0 + back * 1.7, 132.0, 18.0, 18.0), glow, 1.0);
    // The side of the box that a turn shows.
    pen.fill(
        rounded(90.0 + back * 0.7, 190.0, 220.0, 220.0, 56.0),
        STEEL,
        1.0,
    );
    pen.fill(
        rounded(90.0 + dx * 0.1, 190.0, 220.0, 220.0, 56.0),
        NIGHT,
        1.0,
    );
    let (fx, fy) = (dx * 0.5, dy * 0.45);
    pen.fill(
        rounded(118.0 + fx, 236.0 + fy, 164.0, 110.0, 34.0),
        LIGHT,
        1.0,
    );
    for (i, x) in [(0, 236.0), (1, 164.0)] {
        let (x, y) = (
            x + fx * 1.15 + m.gaze.0 * 0.5,
            286.0 + fy * 1.15 + m.gaze.1 * 0.5,
        );
        eye(pen, x, y, m.shut[i], 14.0, None, NIGHT);
        brow(pen, x, y + 6.0, m, i, NIGHT);
    }
    let (x, y) = (200.0 + fx * 1.15, 322.0 + fy * 1.15);
    if m.open > 0.08 {
        let wide = 26.0 - m.round * 10.0 + m.smile * 4.0;
        pen.fill(oval(x, y + 5.0, wide, 3.0 + m.open * 11.0), NIGHT, 1.0);
    } else {
        let wide = 30.0 - m.round * 14.0;
        let p = path(|b| {
            b.move_to(x - wide, y);
            b.quad_to(x, y + 14.0 + m.smile * 8.0, x + wide, y);
        });
        pen.line(p, NIGHT, 6.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::math::{Quat, Y};
    use super::*;

    fn seen(who: Toon, p: &Pose) -> Pixmap {
        let mut m = stage(1280, 720, who == Toon::Robot).unwrap();
        draw(&mut m, who, p);
        m
    }

    fn near(m: &Pixmap, x: f32, y: f32) -> [u8; 3] {
        let k = 720.0 / 434.0;
        let (x, y) = (640.0 + (x - 200.0) * k, 360.0 + (y - 300.0) * k);
        let c = m.pixel(x as u32, y as u32).unwrap();
        [c.red(), c.green(), c.blue()]
    }

    #[test]
    fn at_rest_it_is_the_picture_of_the_design() {
        let m = seen(Toon::Fox, &Pose::default());
        for (x, y, c) in [
            (200.0, 220.0, FUR),
            (152.0, 274.0, INK),
            (200.0, 400.0, CREAM),
            (110.0, 180.0, DARK_FUR),
            (200.0, 480.0, NIGHT),
        ] {
            assert_eq!(near(&m, x, y), c, "{x} {y}");
        }
        let m = seen(Toon::Robot, &Pose::default());
        assert_eq!(near(&m, 200.0, 260.0), LIGHT);
        assert_eq!(near(&m, 200.0, 132.0), LAMP);
    }

    #[test]
    fn it_moves_with_the_person() {
        let mut p = Pose::default();
        p.moves[crate::vision::face::MOVES
            .iter()
            .position(|m| *m == "eyeBlinkLeft")
            .unwrap()] = 0.9;
        let m = seen(Toon::Fox, &p);
        // The left eye of the avatar is on the right of the picture.
        assert_eq!(near(&m, 152.0, 266.0), INK);
        assert_eq!(near(&m, 248.0, 266.0), FUR);
        p.set(Bone::Head, Quat::around(Y, 0.6));
        let t = seen(Toon::Fox, &p);
        assert_ne!(near(&t, 152.0, 266.0), INK);
        assert_eq!(near(&t, 166.0, 268.0), INK);
    }
}

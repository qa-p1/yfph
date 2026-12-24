//! What the camera saw, as turns of bones.
//!
//! The bones have the names and the T-pose of VRM: arms to the sides, palms down, looking along z.
//! No turn means exactly that pose, so the same numbers move an imported avatar and go to VTuber
//! apps.

use super::math::{Quat, V3, X, Y, Z};
use crate::vision::body::Body;
use crate::vision::face::{Face, MOVES};
use crate::vision::hand::Hand;

macro_rules! bones {
    ($($b:ident $name:literal $up:ident),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Bone { $($b),* }

        impl Bone {
            pub const ALL: &'static [Bone] = &[$(Bone::$b),*];

            /// As VRM writes it. Unity starts with a large letter.
            pub fn name(self) -> &'static str {
                match self { $(Bone::$b => $name),* }
            }

            /// The bone it hangs on.
            pub fn parent(self) -> Bone {
                match self { $(Bone::$b => Bone::$up),* }
            }
        }
    };
}

bones! {
    Hips "hips" Hips,
    Spine "spine" Hips,
    Chest "chest" Spine,
    Neck "neck" Chest,
    Head "head" Neck,
    LeftEye "leftEye" Head,
    RightEye "rightEye" Head,
    LeftUpperArm "leftUpperArm" Chest,
    LeftLowerArm "leftLowerArm" LeftUpperArm,
    LeftHand "leftHand" LeftLowerArm,
    RightUpperArm "rightUpperArm" Chest,
    RightLowerArm "rightLowerArm" RightUpperArm,
    RightHand "rightHand" RightLowerArm,
    LeftUpperLeg "leftUpperLeg" Hips,
    LeftLowerLeg "leftLowerLeg" LeftUpperLeg,
    LeftFoot "leftFoot" LeftLowerLeg,
    RightUpperLeg "rightUpperLeg" Hips,
    RightLowerLeg "rightLowerLeg" RightUpperLeg,
    RightFoot "rightFoot" RightLowerLeg,
    LeftThumb1 "leftThumbMetacarpal" LeftHand,
    LeftThumb2 "leftThumbProximal" LeftThumb1,
    LeftThumb3 "leftThumbDistal" LeftThumb2,
    LeftIndex1 "leftIndexProximal" LeftHand,
    LeftIndex2 "leftIndexIntermediate" LeftIndex1,
    LeftIndex3 "leftIndexDistal" LeftIndex2,
    LeftMiddle1 "leftMiddleProximal" LeftHand,
    LeftMiddle2 "leftMiddleIntermediate" LeftMiddle1,
    LeftMiddle3 "leftMiddleDistal" LeftMiddle2,
    LeftRing1 "leftRingProximal" LeftHand,
    LeftRing2 "leftRingIntermediate" LeftRing1,
    LeftRing3 "leftRingDistal" LeftRing2,
    LeftLittle1 "leftLittleProximal" LeftHand,
    LeftLittle2 "leftLittleIntermediate" LeftLittle1,
    LeftLittle3 "leftLittleDistal" LeftLittle2,
    RightThumb1 "rightThumbMetacarpal" RightHand,
    RightThumb2 "rightThumbProximal" RightThumb1,
    RightThumb3 "rightThumbDistal" RightThumb2,
    RightIndex1 "rightIndexProximal" RightHand,
    RightIndex2 "rightIndexIntermediate" RightIndex1,
    RightIndex3 "rightIndexDistal" RightIndex2,
    RightMiddle1 "rightMiddleProximal" RightHand,
    RightMiddle2 "rightMiddleIntermediate" RightMiddle1,
    RightMiddle3 "rightMiddleDistal" RightMiddle2,
    RightRing1 "rightRingProximal" RightHand,
    RightRing2 "rightRingIntermediate" RightRing1,
    RightRing3 "rightRingDistal" RightRing2,
    RightLittle1 "rightLittleProximal" RightHand,
    RightLittle2 "rightLittleIntermediate" RightLittle1,
    RightLittle3 "rightLittleDistal" RightLittle2,
}

impl Bone {
    /// Where it sits on the one before, for somebody of middle size. In metres.
    pub fn offset(self) -> V3 {
        let way = if self.name().starts_with("left") {
            1.0
        } else {
            -1.0
        };
        let finger = |k: usize, first: [f32; 3], next: [f32; 2]| match k {
            0 => first,
            k => [next[k - 1], 0.0, 0.0],
        };
        let k = |b: &str| {
            usize::from(b.ends_with("Intermediate")) + 2 * usize::from(b.ends_with("Distal"))
        };
        let n = self.name();
        let [x, y, z] = match self {
            Bone::Hips => [0.0, 0.95, 0.0],
            Bone::Spine => [0.0, 0.08, 0.0],
            Bone::Chest => [0.0, 0.13, 0.0],
            Bone::Neck => [0.0, 0.25, 0.0],
            Bone::Head => [0.0, 0.09, 0.0],
            Bone::LeftEye | Bone::RightEye => [0.03, 0.06, 0.07],
            Bone::LeftUpperArm | Bone::RightUpperArm => [0.15, 0.19, 0.0],
            Bone::LeftLowerArm | Bone::RightLowerArm => [0.26, 0.0, 0.0],
            Bone::LeftHand | Bone::RightHand => [0.24, 0.0, 0.0],
            Bone::LeftUpperLeg | Bone::RightUpperLeg => [0.09, -0.05, 0.0],
            Bone::LeftLowerLeg | Bone::RightLowerLeg => [0.0, -0.42, 0.0],
            Bone::LeftFoot | Bone::RightFoot => [0.0, -0.4, 0.0],
            Bone::LeftThumb1 | Bone::RightThumb1 => [0.025, -0.005, 0.03],
            Bone::LeftThumb2 | Bone::RightThumb2 => [0.03, 0.0, 0.02],
            Bone::LeftThumb3 | Bone::RightThumb3 => [0.028, 0.0, 0.012],
            _ if n.contains("Index") => finger(k(n), [0.09, 0.0, 0.024], [0.04, 0.025]),
            _ if n.contains("Middle") => finger(k(n), [0.092, 0.0, 0.004], [0.044, 0.028]),
            _ if n.contains("Ring") => finger(k(n), [0.088, 0.0, -0.015], [0.041, 0.026]),
            _ => finger(k(n), [0.08, 0.0, -0.032], [0.032, 0.02]),
        };
        V3(x * way, y, z)
    }
}

const FINGERS: [[[Bone; 3]; 5]; 2] = [
    [
        [Bone::LeftThumb1, Bone::LeftThumb2, Bone::LeftThumb3],
        [Bone::LeftIndex1, Bone::LeftIndex2, Bone::LeftIndex3],
        [Bone::LeftMiddle1, Bone::LeftMiddle2, Bone::LeftMiddle3],
        [Bone::LeftRing1, Bone::LeftRing2, Bone::LeftRing3],
        [Bone::LeftLittle1, Bone::LeftLittle2, Bone::LeftLittle3],
    ],
    [
        [Bone::RightThumb1, Bone::RightThumb2, Bone::RightThumb3],
        [Bone::RightIndex1, Bone::RightIndex2, Bone::RightIndex3],
        [Bone::RightMiddle1, Bone::RightMiddle2, Bone::RightMiddle3],
        [Bone::RightRing1, Bone::RightRing2, Bone::RightRing3],
        [Bone::RightLittle1, Bone::RightLittle2, Bone::RightLittle3],
    ],
];

/// One arm: which way is out, and its bones.
struct Side {
    /// 1 for the left arm, which points along x. -1 for the right one.
    way: f32,
    upper: Bone,
    lower: Bone,
    hand: Bone,
    fingers: &'static [[Bone; 3]; 5],
    shoulder: usize,
    leg: [Bone; 2],
    hip: usize,
}

const SIDES: [Side; 2] = [
    Side {
        way: 1.0,
        upper: Bone::LeftUpperArm,
        lower: Bone::LeftLowerArm,
        hand: Bone::LeftHand,
        fingers: &FINGERS[0],
        shoulder: 11,
        leg: [Bone::LeftUpperLeg, Bone::LeftLowerLeg],
        hip: 23,
    },
    Side {
        way: -1.0,
        upper: Bone::RightUpperArm,
        lower: Bone::RightLowerArm,
        hand: Bone::RightHand,
        fingers: &FINGERS[1],
        shoulder: 12,
        leg: [Bone::RightUpperLeg, Bone::RightLowerLeg],
        hip: 24,
    },
];

/// What one picture gave. Parts that are switched off or not seen are missing.
#[derive(Default)]
pub struct Seen<'a> {
    pub face: Option<&'a Face>,
    /// How much each of [`MOVES`] is made.
    pub moves: Option<&'a [f32]>,
    pub hands: &'a [Hand],
    pub body: Option<&'a Body>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pose {
    turns: Vec<Quat>,
    /// Each of [`MOVES`], 0 to 1.
    pub moves: [f32; 52],
    /// Where the head is, in widths of a face from the middle of the picture; right and up.
    pub lean: (f32, f32),
    pub face: bool,
    /// Left and right.
    pub hands: [bool; 2],
    pub body: bool,
}

impl Default for Pose {
    fn default() -> Self {
        let mut p = Self {
            turns: vec![Quat::NONE; Bone::ALL.len()],
            moves: [0.0; 52],
            lean: (0.0, 0.0),
            face: false,
            hands: [false; 2],
            body: false,
        };
        for s in &SIDES {
            p.rest_arm(s);
        }
        p
    }
}

/// From the picture (y down, z away) to the space of the avatar.
fn from_picture(p: [f32; 3]) -> V3 {
    V3(p[0], -p[1], -p[2])
}

impl Pose {
    pub fn turn(&self, b: Bone) -> Quat {
        self.turns[b as usize]
    }

    pub fn set(&mut self, b: Bone, q: Quat) {
        self.turns[b as usize] = q;
    }

    pub fn move_of(&self, name: &str) -> f32 {
        let at = MOVES.iter().position(|m| *m == name);
        at.map_or(0.0, |i| self.moves[i])
    }

    /// How a bone stands in the room.
    pub fn world(&self, b: Bone) -> Quat {
        if b == Bone::Hips {
            self.turn(b)
        } else {
            self.world(b.parent()) * self.turn(b)
        }
    }

    /// Where a point on a bone is, on a body of middle size. In metres.
    pub fn place(&self, b: Bone, on: V3) -> V3 {
        let at = b.offset() + self.turn(b).turn(on);
        if b == Bone::Hips {
            at
        } else {
            self.place(b.parent(), at)
        }
    }

    fn set_world(&mut self, b: Bone, w: Quat) {
        let up = if b == Bone::Hips {
            Quat::NONE
        } else {
            self.world(b.parent())
        };
        self.set(b, up.back() * w);
    }

    /// Hanging down, a little bent.
    fn rest_arm(&mut self, s: &Side) {
        self.set(s.upper, Quat::around(Z, -1.22 * s.way));
        self.set(s.lower, Quat::around(Y, -0.25 * s.way));
        self.set(s.hand, Quat::NONE);
        for f in s.fingers.iter().skip(1) {
            for b in f {
                self.set(*b, Quat::around(Z, -0.22 * s.way));
            }
        }
        for b in s.fingers[0] {
            self.set(b, Quat::NONE);
        }
    }

    /// Everything that a picture says, at once.
    pub fn of(seen: &Seen, size: (u32, u32)) -> Self {
        let mut p = Self::default();
        let body = seen
            .body
            .filter(|b| b.real.len() == 33 && b.points.len() == 33);
        if let Some(b) = body {
            p.body = true;
            p.torso(b);
        }
        let unit = seen.face.map(|f| p.head(f, size));
        if let Some(m) = seen.moves {
            for (to, from) in p.moves.iter_mut().zip(m) {
                *to = from.clamp(0.0, 1.0);
            }
            p.eyes();
        }
        for (i, s) in SIDES.iter().enumerate() {
            if let Some(b) = body {
                p.arm_of_body(s, b);
                p.leg(s, b);
            }
            let hand = seen
                .hands
                .iter()
                .find(|h| h.right == (s.way < 0.0) && h.points.len() == 21 && h.real.len() == 21);
            let Some(h) = hand else { continue };
            p.hands[i] = true;
            if !p.body {
                let long = (from_picture(h.points[9]) - from_picture(h.points[0])).len();
                let head = seen.face.zip(unit).map_or(
                    // No face in the picture: the hand is held up beside it.
                    (
                        h.points[0][0] - long * 2.4 * s.way,
                        h.points[0][1] - long * 0.9,
                        long * 1.5,
                    ),
                    |(f, wide)| {
                        let (x, y, ..) = f.bounds();
                        (x, y, wide)
                    },
                );
                p.reach(s, head, long, h.points[0]);
            }
            p.hand(s, h);
        }
        p
    }

    /// The hips and the chest, from the lines between the hips and the shoulders.
    fn torso(&mut self, b: &Body) {
        let at = |i: usize| from_picture(b.real[i]);
        let (hl, hr, sl, sr) = (at(23), at(24), at(11), at(12));
        let up = ((sl + sr) - (hl + hr)).unit(Y);
        let stand = |side: V3| {
            let x = (side - up * side.dot(up)).unit(X);
            Quat::axes(x, up, x.cross(up))
        };
        // The hips of somebody who sits in front of the camera are only guessed.
        let sure = b.points[23].1.min(b.points[24].1);
        let hips = Quat::NONE.mix(stand(hl - hr), sure.clamp(0.0, 1.0));
        let chest = stand(sl - sr);
        self.set(Bone::Hips, hips);
        let rest = hips.back() * chest;
        self.set(Bone::Spine, Quat::NONE.mix(rest, 0.5));
        self.set(Bone::Chest, Quat::NONE.mix(rest, 0.5));
    }

    /// Turns the head, and gives the width of the face in pixels.
    fn head(&mut self, f: &Face, size: (u32, u32)) -> f32 {
        self.face = true;
        let at = |i: usize| f.points.get(i).copied().map_or(V3::default(), from_picture);
        let side = at(263) - at(33);
        let up = (at(10) - at(152)).unit(Y);
        let x = (side - up * side.dot(up)).unit(X);
        let w = Quat::axes(x, up, x.cross(up));
        let above = self.world(Bone::Chest).back() * w;
        // The neck does a part of it.
        self.set(Bone::Neck, Quat::NONE.mix(above, 0.4));
        self.set_world(Bone::Head, w);
        let wide = (at(454) - at(234)).len().max(1.0);
        let (cx, cy, ..) = f.bounds();
        self.lean = (
            ((cx - size.0 as f32 / 2.0) / wide).clamp(-3.0, 3.0),
            ((size.1 as f32 / 2.0 - cy) / wide).clamp(-3.0, 3.0),
        );
        if !self.body {
            // The upper body follows the head a little, or it would look like a statue.
            let roll = Quat::around(Z, (-self.lean.0 * 0.05).clamp(-0.12, 0.12));
            let twist = Quat::NONE.mix(above, 0.12);
            self.set(Bone::Spine, roll);
            self.set(Bone::Chest, twist);
            let left = self.world(Bone::Chest).back() * w;
            self.set(Bone::Neck, Quat::NONE.mix(left, 0.4));
            self.set_world(Bone::Head, w);
        }
        wide
    }

    /// Looks straight ahead: the head was only used to find the hands.
    pub fn still_head(&mut self) {
        for b in [Bone::Neck, Bone::Head] {
            self.set(b, Quat::NONE);
        }
        if !self.body {
            self.set(Bone::Spine, Quat::NONE);
            self.set(Bone::Chest, Quat::NONE);
        }
        self.lean = (0.0, 0.0);
    }

    fn eyes(&mut self) {
        let m = |n: &str| self.move_of(n);
        // Positive looks to the left of the avatar, and up.
        let left = (m("eyeLookOutLeft") - m("eyeLookInLeft") + m("eyeLookInRight")
            - m("eyeLookOutRight"))
            / 2.0;
        let up = (m("eyeLookUpLeft") + m("eyeLookUpRight")
            - m("eyeLookDownLeft")
            - m("eyeLookDownRight"))
            / 2.0;
        let q = Quat::around(Y, left * 0.3) * Quat::around(X, -up * 0.2);
        self.set(Bone::LeftEye, q);
        self.set(Bone::RightEye, q);
    }

    /// Stands an arm along two directions in the room.
    fn arm(&mut self, s: &Side, upper: V3, lower: V3) {
        let (u, l) = (upper.unit(X * s.way), lower.unit(X * s.way));
        // The elbow bends around this. A straight arm has no such line, and keeps its palm down.
        let bend = u.cross(l) * -s.way;
        let flat = Y - u * u.dot(Y);
        let k = (bend.len() * 3.0).min(1.0);
        let hinge = (flat.unit(Z) * (1.0 - k) + bend.unit(Y) * k).unit(Y);
        let stand = |d: V3| {
            let y = (hinge - d * d.dot(hinge)).unit(Y);
            let x = d * s.way;
            Quat::axes(x, y, x.cross(y))
        };
        self.set_world(s.upper, stand(u));
        self.set_world(s.lower, stand(l));
        self.set(s.hand, Quat::NONE);
    }

    fn arm_of_body(&mut self, s: &Side, b: &Body) {
        let (a, e, w) = (s.shoulder, s.shoulder + 2, s.shoulder + 4);
        if b.points[a].1.min(b.points[e].1) < 0.4 {
            return;
        }
        let at = |i: usize| from_picture(b.real[i]);
        let upper = at(e) - at(a);
        let lower = if b.points[w].1 < 0.35 {
            upper
        } else {
            at(w) - at(e)
        };
        self.arm(s, upper, lower);
    }

    fn leg(&mut self, s: &Side, b: &Body) {
        let (h, k, a) = (s.hip, s.hip + 2, s.hip + 4);
        if b.points[h].1.min(b.points[k].1) < 0.5 {
            return;
        }
        let at = |i: usize| from_picture(b.real[i]);
        let hips = self.world(Bone::Hips);
        let thigh = hips.back().turn((at(k) - at(h)).unit(-Y));
        let upper = Quat::between(-Y, thigh);
        self.set(s.leg[0], upper);
        if b.points[a].1 > 0.5 {
            let shin = (hips * upper).back().turn((at(a) - at(k)).unit(-Y));
            self.set(s.leg[1], Quat::between(-Y, shin));
        }
    }

    /// Without a body: where the hand is beside the face says where the arm goes. All in metres.
    /// `head` is where the face is and how wide, `long` the length of the palm, `w` the wrist.
    fn reach(&mut self, s: &Side, head: (f32, f32, f32), long: f32, w: [f32; 3]) {
        const FACE: f32 = 0.145;
        const UPPER: f32 = 0.27;
        const LOWER: f32 = 0.25;
        let (cx, cy, wide) = head;
        // A hand that looks larger than it should beside the face is closer to the camera.
        let near = long / wide * FACE / 0.095;
        let forward = (0.12 + (near - 1.0) * 0.45).clamp(0.05, 0.42);
        let k = FACE / wide / near.clamp(0.8, 2.0);
        let wrist = V3((w[0] - cx) * k, (cy - w[1]) * k, forward);
        let shoulder = V3(0.17 * s.way, -0.24, -0.04);
        let to = wrist - shoulder;
        let far = to.len().clamp(0.08, UPPER + LOWER - 0.005);
        let d = to.unit(X * s.way);
        // The elbow is below the line and a little outside.
        let hint = V3(0.55 * s.way, -1.0, -0.15);
        let out = (hint - d * hint.dot(d)).unit(-Y);
        let along = (UPPER * UPPER - LOWER * LOWER + far * far) / (2.0 * far);
        let off = (UPPER * UPPER - along * along).max(0.0).sqrt();
        let elbow = d * along + out * off;
        self.arm(s, elbow, d * far - elbow);
    }

    /// The palm and every finger.
    fn hand(&mut self, s: &Side, h: &Hand) {
        let at = |i: usize| from_picture(h.real[i]);
        let ahead = (at(9) - at(0)).unit(X * s.way);
        let side = at(5) - at(17);
        let z = (side - ahead * side.dot(ahead)).unit(Z);
        let x = ahead * s.way;
        let w = Quat::axes(x, z.cross(x), z);
        // A wrist does not turn further than this. Twice as far is a mistake of the camera.
        let local = self.world(s.lower).back() * w;
        if local.angle() < 2.4 {
            self.set(s.hand, local.at_most(1.7));
        }
        for (i, f) in s.fingers.iter().enumerate() {
            let p = |k: usize| at(if k == 0 { 0 } else { i * 4 + k });
            for (k, b) in f.iter().enumerate() {
                let (a, m, e) = (p(k), p(k + 1), p(k + 2));
                let bend = (m - a).unit(X).dot((e - m).unit(X)).clamp(-1.0, 1.0).acos();
                let q = if i == 0 {
                    // The thumb bends over the palm, and starts beside it.
                    let by = if k == 0 { bend - 0.45 } else { bend };
                    Quat::around(Y, by.clamp(-0.4, 0.9) * 0.7 * s.way)
                } else {
                    let by = if k == 0 { bend - 0.12 } else { bend };
                    Quat::around(Z, -by.clamp(-0.2, 1.7) * s.way)
                };
                self.set(*b, q);
            }
        }
    }

    /// Goes on towards `to` without trembling. `dt` in seconds.
    pub fn follow(&mut self, to: &Self, dt: f32) {
        for (a, b) in self.turns.iter_mut().zip(&to.turns) {
            // Small changes are mostly noise, large ones are meant.
            let far = (a.back() * *b).angle();
            let k = 1.0 - (-dt * (7.0 + 40.0 * far)).exp();
            *a = a.mix(*b, k);
        }
        for (i, (a, b)) in self.moves.iter_mut().zip(&to.moves).enumerate() {
            // Blinks are quick.
            let quick = MOVES[i].starts_with("eyeBlink") || MOVES[i] == "jawOpen";
            let k = 1.0 - (-dt * if quick { 45.0 } else { 18.0 }).exp();
            *a += (b - *a) * k;
        }
        let k = 1.0 - (-dt * 10.0f32).exp();
        self.lean.0 += (to.lean.0 - self.lean.0) * k;
        self.lean.1 += (to.lean.1 - self.lean.1) * k;
        (self.face, self.hands, self.body) = (to.face, to.hands, to.body);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(turn: Quat) -> Face {
        // Only the points that are used, in pixels, looking at the camera.
        let mut points = vec![[0.0; 3]; 478];
        let put = |points: &mut Vec<[f32; 3]>, i: usize, v: V3| {
            let v = turn.turn(v);
            points[i] = [640.0 + v.0, 360.0 - v.1, -v.2];
        };
        put(&mut points, 33, V3(-50.0, 30.0, 0.0));
        put(&mut points, 263, V3(50.0, 30.0, 0.0));
        put(&mut points, 10, V3(0.0, 90.0, 0.0));
        put(&mut points, 152, V3(0.0, -90.0, 0.0));
        put(&mut points, 234, V3(-75.0, 0.0, -40.0));
        put(&mut points, 454, V3(75.0, 0.0, -40.0));
        for p in &mut points {
            if *p == [0.0; 3] {
                *p = [640.0, 360.0, 0.0];
            }
        }
        Face { points, sure: 1.0 }
    }

    fn near(a: V3, b: V3) {
        assert!((a - b).len() < 0.06, "{a:?} {b:?}");
    }

    #[test]
    fn the_head_turns_like_the_face() {
        for q in [
            Quat::NONE,
            Quat::around(Y, 0.5),
            Quat::around(X, -0.3) * Quat::around(Z, 0.2),
        ] {
            let f = face(q);
            let seen = Seen {
                face: Some(&f),
                ..Seen::default()
            };
            let p = Pose::of(&seen, (1280, 720));
            near(p.world(Bone::Head).turn(Z), q.turn(Z));
            near(p.world(Bone::Head).turn(Y), q.turn(Y));
        }
    }

    /// A hand of a person who shows the palm to the camera, fingers up.
    fn hand(right: bool, at: (f32, f32)) -> Hand {
        let way = if right { -1.0 } else { 1.0 };
        let mut real = vec![[0.0f32; 3]; 21];
        let mut set = |i: usize, x: f32, y: f32| real[i] = [x * way, -y, 0.0];
        set(0, 0.0, 0.0);
        for (f, x) in [(1, -0.03), (2, -0.012), (3, 0.006), (4, 0.022)] {
            for k in 0..4 {
                set(f * 4 + 1 + k, x, 0.09 + 0.03 * k as f32);
            }
        }
        for k in 0..4 {
            set(1 + k, -0.03 - 0.012 * k as f32, 0.03 + 0.02 * k as f32);
        }
        let points = real
            .iter()
            .map(|p| [at.0 + p[0] * 1000.0, at.1 + p[1] * 1000.0, 0.0])
            .collect();
        Hand {
            points,
            real,
            right,
            sure: 1.0,
        }
    }

    #[test]
    fn a_raised_hand_shows_the_palm() {
        let f = face(Quat::NONE);
        for right in [false, true] {
            let way = if right { -1.0 } else { 1.0 };
            // Beside the shoulder on its own side.
            let h = hand(right, (640.0 + 320.0 * way, 500.0));
            let seen = Seen {
                face: Some(&f),
                hands: std::slice::from_ref(&h),
                ..Seen::default()
            };
            let p = Pose::of(&seen, (1280, 720));
            assert_eq!(p.hands, [!right, right]);
            let s = &SIDES[usize::from(right)];
            // The fingers point up and the palm (down in the T-pose) looks at the camera.
            let w = p.world(s.hand);
            let up = w.turn(X * way);
            let palm = w.turn(-Y);
            assert!(up.1 > 0.75, "{up:?}");
            assert!(palm.2 > 0.6, "{palm:?}");
            // The hand is at the side, and the elbow lower than the hand.
            let elbow = p.world(s.upper).turn(X * way) * 0.27;
            let wrist = elbow + p.world(s.lower).turn(X * way) * 0.25;
            assert!(
                wrist.0 * way > 0.05 && wrist.1 > elbow.1,
                "{elbow:?} {wrist:?}"
            );
            // The other arm hangs.
            let o = &SIDES[usize::from(!right)];
            assert!(p.world(o.upper).turn(X * -way).1 < -0.8);
        }
    }

    #[test]
    fn a_fist_bends_and_a_flat_hand_does_not() {
        let f = face(Quat::NONE);
        let mut h = hand(false, (960.0, 500.0));
        let bend = |h: &Hand| {
            let seen = Seen {
                face: Some(&f),
                hands: std::slice::from_ref(h),
                ..Seen::default()
            };
            Pose::of(&seen, (1280, 720)).turn(Bone::LeftMiddle2).angle()
        };
        assert!(bend(&h) < 0.1);
        // The last two parts of the middle finger go back towards the camera and down.
        h.real[11] = [h.real[10][0], h.real[10][1], -0.03];
        h.real[12] = [h.real[10][0], h.real[10][1] + 0.03, -0.03];
        assert!(bend(&h) > 1.2);
    }

    #[test]
    fn a_body_with_its_arms_out_is_the_t_pose() {
        let mut real = vec![[0.0f32; 3]; 33];
        let mut set = |i: usize, x: f32, y: f32| real[i] = [x, -y, 0.0];
        for (i, way) in [(0, 1.0), (1, -1.0)] {
            set(11 + i, 0.18 * way, 0.5);
            set(13 + i, 0.45 * way, 0.5);
            set(15 + i, 0.7 * way, 0.5);
            set(23 + i, 0.1 * way, 0.0);
            set(25 + i, 0.1 * way, -0.45);
            set(27 + i, 0.1 * way, -0.9);
        }
        let body = Body {
            points: vec![([0.0, 0.0], 1.0); 33],
            real,
        };
        let seen = Seen {
            body: Some(&body),
            ..Seen::default()
        };
        let p = Pose::of(&seen, (1280, 720));
        for b in Bone::ALL {
            let finger = Bone::LeftThumb1 <= *b;
            if !finger {
                assert!(p.turn(*b).angle() < 0.05, "{b:?} {}", p.turn(*b).angle());
            }
        }
    }

    #[test]
    fn it_follows_without_trembling() {
        let mut p = Pose::default();
        let mut to = Pose::default();
        to.set(Bone::Head, Quat::around(Y, 0.6));
        for _ in 0..10 {
            p.follow(&to, 0.033);
        }
        assert!((p.turn(Bone::Head).angle() - 0.6).abs() < 0.05);
        // Noise of a third of a degree becomes much less.
        let mut most = 0.0f32;
        for i in 0..60 {
            let n = if i % 2 == 0 { 0.606 } else { 0.594 };
            to.set(Bone::Head, Quat::around(Y, n));
            p.follow(&to, 0.033);
            if i > 30 {
                most = most.max((p.turn(Bone::Head).angle() - 0.6).abs());
            }
        }
        assert!(most < 0.002, "{most}");
    }
}

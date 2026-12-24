//! The little geometry that an avatar needs. Right is x, up is y, and an avatar looks along z, so its
//! own left hand is on the side of x.

use std::ops::{Add, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct V3(pub f32, pub f32, pub f32);

impl V3 {
    pub fn dot(self, o: Self) -> f32 {
        self.0 * o.0 + self.1 * o.1 + self.2 * o.2
    }
    pub fn cross(self, o: Self) -> Self {
        Self(
            self.1 * o.2 - self.2 * o.1,
            self.2 * o.0 - self.0 * o.2,
            self.0 * o.1 - self.1 * o.0,
        )
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    /// The same direction, one long. `or` when it has none.
    pub fn unit(self, or: Self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            self * (1.0 / l)
        } else {
            or
        }
    }
    pub fn mix(self, o: Self, k: f32) -> Self {
        self + (o - self) * k
    }
}

impl Add for V3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self(self.0 + o.0, self.1 + o.1, self.2 + o.2)
    }
}
impl Sub for V3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self(self.0 - o.0, self.1 - o.1, self.2 - o.2)
    }
}
impl Mul<f32> for V3 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self(self.0 * k, self.1 * k, self.2 * k)
    }
}
impl Neg for V3 {
    type Output = Self;
    fn neg(self) -> Self {
        self * -1.0
    }
}

pub const X: V3 = V3(1.0, 0.0, 0.0);
pub const Y: V3 = V3(0.0, 1.0, 0.0);
pub const Z: V3 = V3(0.0, 0.0, 1.0);

/// A turn, as x, y, z, w.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat(pub f32, pub f32, pub f32, pub f32);

impl Default for Quat {
    fn default() -> Self {
        Self::NONE
    }
}

impl Quat {
    pub const NONE: Self = Self(0.0, 0.0, 0.0, 1.0);

    /// Around an axis, in radians.
    pub fn around(axis: V3, by: f32) -> Self {
        let (s, c) = (by / 2.0).sin_cos();
        Self(axis.0 * s, axis.1 * s, axis.2 * s, c)
    }

    /// The turn that brings the three axes to `x`, `y` and `z`, which stand upright on each other.
    pub fn axes(x: V3, y: V3, z: V3) -> Self {
        let t = x.0 + y.1 + z.2;
        let q = if t > 0.0 {
            let s = (t + 1.0).sqrt() * 2.0;
            Self((y.2 - z.1) / s, (z.0 - x.2) / s, (x.1 - y.0) / s, s / 4.0)
        } else if x.0 > y.1 && x.0 > z.2 {
            let s = (1.0 + x.0 - y.1 - z.2).max(1e-9).sqrt() * 2.0;
            Self(s / 4.0, (y.0 + x.1) / s, (z.0 + x.2) / s, (y.2 - z.1) / s)
        } else if y.1 > z.2 {
            let s = (1.0 + y.1 - x.0 - z.2).max(1e-9).sqrt() * 2.0;
            Self((y.0 + x.1) / s, s / 4.0, (z.1 + y.2) / s, (z.0 - x.2) / s)
        } else {
            let s = (1.0 + z.2 - x.0 - y.1).max(1e-9).sqrt() * 2.0;
            Self((z.0 + x.2) / s, (z.1 + y.2) / s, s / 4.0, (x.1 - y.0) / s)
        };
        q.unit()
    }

    /// The shortest turn from one direction to another.
    pub fn between(a: V3, b: V3) -> Self {
        let (a, b) = (a.unit(X), b.unit(X));
        let d = a.dot(b);
        if d < -0.9999 {
            // Straight back: around anything that stands upright on it.
            let side = if a.0.abs() < 0.9 { X } else { Y };
            return Self::around(a.cross(side).unit(Y), std::f32::consts::PI);
        }
        let c = a.cross(b);
        Self(c.0, c.1, c.2, 1.0 + d).unit()
    }

    pub fn unit(self) -> Self {
        let l = (self.0 * self.0 + self.1 * self.1 + self.2 * self.2 + self.3 * self.3).sqrt();
        if l > 1e-9 && l.is_finite() {
            Self(self.0 / l, self.1 / l, self.2 / l, self.3 / l)
        } else {
            Self::NONE
        }
    }

    pub fn back(self) -> Self {
        Self(-self.0, -self.1, -self.2, self.3)
    }

    pub fn turn(self, v: V3) -> V3 {
        let u = V3(self.0, self.1, self.2);
        let t = u.cross(v) * 2.0;
        v + t * self.3 + u.cross(t)
    }

    /// Part of the way to `o`.
    pub fn mix(self, o: Self, k: f32) -> Self {
        let d = self.0 * o.0 + self.1 * o.1 + self.2 * o.2 + self.3 * o.3;
        let s = if d < 0.0 { -k } else { k };
        let r = 1.0 - k;
        Self(
            self.0 * r + o.0 * s,
            self.1 * r + o.1 * s,
            self.2 * r + o.2 * s,
            self.3 * r + o.3 * s,
        )
        .unit()
    }

    /// How far it turns, in radians.
    pub fn angle(self) -> f32 {
        2.0 * self.3.abs().min(1.0).acos()
    }

    /// Not further than this.
    pub fn at_most(self, radians: f32) -> Self {
        let a = self.angle();
        if a <= radians {
            self
        } else {
            Self::NONE.mix(self, radians / a)
        }
    }
}

impl Mul for Quat {
    type Output = Self;
    /// First `o`, then `self`.
    fn mul(self, o: Self) -> Self {
        Self(
            self.3 * o.0 + self.0 * o.3 + self.1 * o.2 - self.2 * o.1,
            self.3 * o.1 - self.0 * o.2 + self.1 * o.3 + self.2 * o.0,
            self.3 * o.2 + self.0 * o.1 - self.1 * o.0 + self.2 * o.3,
            self.3 * o.3 - self.0 * o.0 - self.1 * o.1 - self.2 * o.2,
        )
    }
}

/// Moves, turns and sizes a point: three rows of four.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place(pub [[f32; 4]; 3]);

impl Default for Place {
    fn default() -> Self {
        Self::new(V3::default(), Quat::NONE, V3(1.0, 1.0, 1.0))
    }
}

impl Place {
    pub fn new(at: V3, turn: Quat, size: V3) -> Self {
        let (x, y, z) = (
            turn.turn(X) * size.0,
            turn.turn(Y) * size.1,
            turn.turn(Z) * size.2,
        );
        Self([
            [x.0, y.0, z.0, at.0],
            [x.1, y.1, z.1, at.1],
            [x.2, y.2, z.2, at.2],
        ])
    }

    /// As glTF writes it: sixteen numbers, column by column.
    pub fn columns(m: &[f32; 16]) -> Self {
        Self(std::array::from_fn(|r| {
            std::array::from_fn(|c| m[c * 4 + r])
        }))
    }

    pub fn point(&self, p: V3) -> V3 {
        let r = |i: usize| {
            let m = self.0[i];
            m[0] * p.0 + m[1] * p.1 + m[2] * p.2 + m[3]
        };
        V3(r(0), r(1), r(2))
    }

    pub fn way(&self, p: V3) -> V3 {
        let r = |i: usize| {
            let m = self.0[i];
            m[0] * p.0 + m[1] * p.1 + m[2] * p.2
        };
        V3(r(0), r(1), r(2))
    }

    pub fn at(&self) -> V3 {
        V3(self.0[0][3], self.0[1][3], self.0[2][3])
    }

    /// Only the turn, without the size.
    pub fn rotation(&self) -> Quat {
        let col = |c: usize| V3(self.0[0][c], self.0[1][c], self.0[2][c]);
        Quat::axes(col(0).unit(X), col(1).unit(Y), col(2).unit(Z))
    }
}

impl Mul for Place {
    type Output = Self;
    /// First `o`, then `self`.
    fn mul(self, o: Self) -> Self {
        Self(std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                let own = if c == 3 { self.0[r][3] } else { 0.0 };
                (0..3).map(|k| self.0[r][k] * o.0[k][c]).sum::<f32>() + own
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V3, b: V3) {
        assert!((a - b).len() < 1e-4, "{a:?} {b:?}");
    }

    #[test]
    fn turns_do_what_they_say() {
        let q = Quat::around(Z, std::f32::consts::FRAC_PI_2);
        near(q.turn(X), Y);
        near((q * q).turn(X), -X);
        near(q.back().turn(Y), X);
        let p = Quat::around(X, 0.7) * Quat::around(Y, -1.2) * q;
        let same = Quat::axes(p.turn(X), p.turn(Y), p.turn(Z));
        near(same.turn(V3(1.0, 2.0, 3.0)), p.turn(V3(1.0, 2.0, 3.0)));
        for (a, b) in [(X, -X), (Y, -Y), (X, Z), (V3(1.0, 2.0, 3.0), Y)] {
            near(Quat::between(a, b).turn(a.unit(X)), b.unit(X));
        }
        assert!((Quat::around(Y, 1.0).at_most(0.4).angle() - 0.4).abs() < 0.02);
    }

    #[test]
    fn places_go_one_after_the_other() {
        let a = Place::new(V3(1.0, 0.0, 0.0), Quat::around(Z, 1.0), V3(2.0, 2.0, 2.0));
        let b = Place::new(V3(0.0, 3.0, 0.0), Quat::around(X, 0.5), V3(1.0, 1.0, 1.0));
        let p = V3(0.3, -0.7, 2.0);
        near((a * b).point(p), a.point(b.point(p)));
        near(a.rotation().turn(X), Quat::around(Z, 1.0).turn(X));
    }
}

//! Faces: where they are, 478 points on one, and how much each part moves (52 numbers with the
//! names that Apple's face tracking and VTuber apps use). MediaPipe's face models.

use std::path::{Path, PathBuf};

use super::net::Net;
use super::view::View;
use super::{anchors, sigmoid};
use crate::media::frame::Frame;

/// A face in the picture, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub sure: f32,
    /// Right eye, left eye, nose, mouth.
    pub marks: [(f32, f32); 4],
}

/// Finds faces.
pub struct Finder {
    net: Net,
    places: Vec<(f32, f32)>,
}

impl Finder {
    pub fn open(models: &Path) -> Result<Self, String> {
        Ok(Self {
            net: Net::open(models, "face.onnx")?,
            places: anchors(&[(16, 2), (8, 6)]),
        })
    }

    /// The faces, the biggest first. Small ones are searched part by part.
    pub fn find(&self, f: &Frame) -> Vec<Spot> {
        let near = self.within(f, View::whole(f));
        if !near.is_empty() {
            return near;
        }
        let (w, h) = (f.width as f32, f.height as f32);
        let side = w.min(h) * 0.55;
        let steps = |n: f32| ((n / side * 1.5).ceil() as usize).max(1);
        let (nx, ny) = (steps(w), steps(h));
        let at = |i: usize, n: usize, all: f32| match n {
            1 => all / 2.0,
            _ => side / 2.0 + (all - side) * i as f32 / (n - 1) as f32,
        };
        for y in 0..ny {
            for x in 0..nx {
                let found = self.within(
                    f,
                    View {
                        cx: at(x, nx, w),
                        cy: at(y, ny, h),
                        w: side,
                        h: side,
                        angle: 0.0,
                    },
                );
                if !found.is_empty() {
                    return found;
                }
            }
        }
        Vec::new()
    }

    fn within(&self, f: &Frame, view: View) -> Vec<Spot> {
        let data = view.numbers(f, 128, 128, (-1.0, 1.0), false);
        let Some(got) = self.net.run(&[1, 128, 128, 3], data) else {
            return Vec::new();
        };
        let (Some(boxes), Some(sure)) = (
            got.iter().find(|o| o.len() == 896 * 16),
            got.iter().find(|o| o.len() == 896),
        ) else {
            return Vec::new();
        };
        let mut found: Vec<Spot> = Vec::new();
        for (i, &(ax, ay)) in self.places.iter().enumerate() {
            let sure = sigmoid(sure[i]);
            if sure < 0.5 {
                continue;
            }
            let b = &boxes[i * 16..i * 16 + 16];
            let at = |k: usize| view.to_picture(ax + b[k] / 128.0, ay + b[k + 1] / 128.0);
            let (cx, cy) = at(0);
            found.push(Spot {
                cx,
                cy,
                w: b[2] / 128.0 * view.w,
                h: b[3] / 128.0 * view.h,
                sure,
                marks: [at(4), at(6), at(8), at(10)],
            });
        }
        found.sort_by(|a, b| b.sure.total_cmp(&a.sure));
        let mut out: Vec<Spot> = Vec::new();
        for s in found {
            let same = |o: &Spot| {
                super::view::overlap((s.cx, s.cy, s.w, s.h), (o.cx, o.cy, o.w, o.h)) > 0.3
            };
            if !out.iter().any(same) {
                out.push(s);
            }
        }
        out.sort_by(|a, b| (b.w * b.h).total_cmp(&(a.w * a.h)));
        out
    }
}

/// The names of the 52 movements, in the model's order. The first one says nothing.
pub const MOVES: [&str; 52] = [
    "_neutral",
    "browDownLeft",
    "browDownRight",
    "browInnerUp",
    "browOuterUpLeft",
    "browOuterUpRight",
    "cheekPuff",
    "cheekSquintLeft",
    "cheekSquintRight",
    "eyeBlinkLeft",
    "eyeBlinkRight",
    "eyeLookDownLeft",
    "eyeLookDownRight",
    "eyeLookInLeft",
    "eyeLookInRight",
    "eyeLookOutLeft",
    "eyeLookOutRight",
    "eyeLookUpLeft",
    "eyeLookUpRight",
    "eyeSquintLeft",
    "eyeSquintRight",
    "eyeWideLeft",
    "eyeWideRight",
    "jawForward",
    "jawLeft",
    "jawOpen",
    "jawRight",
    "mouthClose",
    "mouthDimpleLeft",
    "mouthDimpleRight",
    "mouthFrownLeft",
    "mouthFrownRight",
    "mouthFunnel",
    "mouthLeft",
    "mouthLowerDownLeft",
    "mouthLowerDownRight",
    "mouthPressLeft",
    "mouthPressRight",
    "mouthPucker",
    "mouthRight",
    "mouthRollLower",
    "mouthRollUpper",
    "mouthShrugLower",
    "mouthShrugUpper",
    "mouthSmileLeft",
    "mouthSmileRight",
    "mouthStretchLeft",
    "mouthStretchRight",
    "mouthUpperUpLeft",
    "mouthUpperUpRight",
    "noseSneerLeft",
    "noseSneerRight",
];

/// The points that the movements are read from.
const MOVE_POINTS: [usize; 146] = [
    0, 1, 4, 5, 6, 7, 8, 10, 13, 14, 17, 21, 33, 37, 39, 40, 46, 52, 53, 54, 55, 58, 61, 63, 65,
    66, 67, 70, 78, 80, 81, 82, 84, 87, 88, 91, 93, 95, 103, 105, 107, 109, 127, 132, 133, 136,
    144, 145, 146, 148, 149, 150, 152, 153, 154, 155, 157, 158, 159, 160, 161, 162, 163, 168, 172,
    173, 176, 178, 181, 185, 191, 195, 197, 234, 246, 249, 251, 263, 267, 269, 270, 276, 282, 283,
    284, 285, 288, 291, 293, 295, 296, 297, 300, 308, 310, 311, 312, 314, 317, 318, 321, 323, 324,
    332, 334, 336, 338, 356, 361, 362, 365, 373, 374, 375, 377, 378, 379, 380, 381, 382, 384, 385,
    386, 387, 388, 389, 390, 397, 398, 400, 402, 405, 409, 415, 454, 466, 468, 469, 470, 471, 472,
    473, 474, 475, 476, 477,
];

/// The points of one face, in pixels, with depth in the same measure.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    pub points: Vec<[f32; 3]>,
    pub sure: f32,
}

/// Which way a head is turned, in degrees. Right, up and clockwise are seen from the person.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Turn {
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

impl Face {
    fn at(&self, i: usize) -> [f32; 3] {
        self.points.get(i).copied().unwrap_or_default()
    }

    /// The middle and size of the face.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &self.points {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        ((x0 + x1) / 2.0, (y0 + y1) / 2.0, x1 - x0, y1 - y0)
    }

    pub fn turn(&self) -> Turn {
        let (r, l) = (self.at(33), self.at(263));
        let (top, chin) = (self.at(10), self.at(152));
        let across = [l[0] - r[0], l[1] - r[1], l[2] - r[2]];
        let down = [chin[0] - top[0], chin[1] - top[1], chin[2] - top[2]];
        Turn {
            // The left eye of the person further away: the head is turned to their left.
            yaw: -across[2]
                .atan2(across[0].hypot(across[1]).max(1e-3))
                .to_degrees(),
            // A chin closer than the forehead: looking up.
            pitch: -down[2].atan2(down[0].hypot(down[1]).max(1e-3)).to_degrees(),
            roll: across[1].atan2(across[0]).to_degrees(),
        }
    }
}

/// Follows the points of one face from picture to picture.
pub struct Reader {
    models: PathBuf,
    net: Net,
    moves: Option<Net>,
    finder: Finder,
    last: Option<View>,
}

impl Reader {
    pub fn open(models: &Path) -> Result<Self, String> {
        Ok(Self {
            models: models.to_path_buf(),
            net: Net::open(models, "face_points.onnx")?,
            moves: None,
            finder: Finder::open(models)?,
            last: None,
        })
    }

    pub fn read(&mut self, f: &Frame) -> Option<Face> {
        for again in [false, true] {
            let view = match self.last.take() {
                Some(v) => v,
                None => {
                    let s = self.finder.find(f).into_iter().next()?;
                    let [r, l, ..] = s.marks;
                    let side = s.w.max(s.h) * 1.5;
                    View {
                        cx: s.cx,
                        cy: s.cy,
                        w: side,
                        h: side,
                        angle: (l.1 - r.1).atan2(l.0 - r.0),
                    }
                }
            };
            if let Some(face) = self.points(f, view) {
                let (cx, cy, w, h) = face.bounds();
                let (r, l) = (face.at(33), face.at(263));
                let side = w.max(h) * 1.5;
                self.last = Some(View {
                    cx,
                    cy,
                    w: side,
                    h: side,
                    angle: (l[1] - r[1]).atan2(l[0] - r[0]),
                });
                return Some(face);
            }
            if again {
                break;
            }
        }
        None
    }

    fn points(&self, f: &Frame, view: View) -> Option<Face> {
        let data = view.numbers(f, 256, 256, (0.0, 1.0), false);
        let got = self.net.run(&[1, 256, 256, 3], data)?;
        let raw = got.iter().find(|o| o.len() == 1434)?;
        let sure = *got.iter().find(|o| o.len() == 1)?.first()?;
        if sure < 0.5 {
            return None;
        }
        let points = raw
            .chunks_exact(3)
            .map(|p| {
                let (x, y) = view.to_picture(p[0] / 256.0, p[1] / 256.0);
                [x, y, p[2] / 256.0 * view.w]
            })
            .collect();
        Some(Face { points, sure })
    }

    /// How much each of [`MOVES`] is made, 0 to 1.
    pub fn moves(&mut self, face: &Face) -> Option<Vec<f32>> {
        if self.moves.is_none() {
            match Net::open(&self.models, "face_moves.onnx") {
                Ok(n) => self.moves = Some(n),
                Err(e) => {
                    log::warn!("face movements: {e}");
                    return None;
                }
            }
        }
        let data = MOVE_POINTS
            .iter()
            .flat_map(|&i| [face.at(i)[0], face.at(i)[1]])
            .collect();
        let got = self.moves.as_ref()?.run(&[1, 146, 2], data)?;
        got.into_iter().next().filter(|m| m.len() == MOVES.len())
    }
}

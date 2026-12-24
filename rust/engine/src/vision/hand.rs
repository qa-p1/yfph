//! Hands: where they are and 21 points on each. MediaPipe's hand models.

use std::path::Path;

use super::net::Net;
use super::view::{off_upright, overlap, View};
use super::{anchors, sigmoid};
use crate::media::frame::Frame;

/// The points of a hand: 0 is the wrist, then four for each finger from the thumb on.
#[derive(Debug, Clone, PartialEq)]
pub struct Hand {
    /// In pixels of the picture, with depth in the same measure.
    pub points: Vec<[f32; 3]>,
    /// In metres, around the middle of the hand.
    pub real: Vec<[f32; 3]>,
    /// The person's right hand, in a picture that is not mirrored.
    pub right: bool,
    pub sure: f32,
}

pub struct Hands {
    palm: Net,
    net: Net,
    places: Vec<(f32, f32)>,
    last: Vec<View>,
    /// Pictures since hands were searched everywhere.
    since: u32,
}

/// A second hand is looked for this often while only one is followed.
const SEARCH_EVERY: u32 = 8;

impl Hands {
    pub fn open(models: &Path) -> Result<Self, String> {
        Ok(Self {
            palm: Net::open(models, "palm.onnx")?,
            net: Net::open(models, "hand_points.onnx")?,
            places: anchors(&[(24, 2), (12, 6)]),
            last: Vec::new(),
            since: SEARCH_EVERY,
        })
    }

    /// Up to `most` hands.
    pub fn read(&mut self, f: &Frame, most: usize) -> Vec<Hand> {
        let mut views = std::mem::take(&mut self.last);
        self.since += 1;
        if views.len() < most && (views.is_empty() || self.since >= SEARCH_EVERY) {
            self.since = 0;
            for v in self.search(f) {
                let same = |o: &View| overlap((v.cx, v.cy, v.w, v.h), (o.cx, o.cy, o.w, o.h)) > 0.3;
                if views.len() < most && !views.iter().any(same) {
                    views.push(v);
                }
            }
        }
        let mut out = Vec::new();
        for v in views {
            let Some(h) = self.points(f, v) else { continue };
            let next = follow(&h);
            let twice = self
                .last
                .iter()
                .any(|o| overlap((next.cx, next.cy, next.w, next.h), (o.cx, o.cy, o.w, o.h)) > 0.5);
            if !twice {
                self.last.push(next);
                out.push(h);
            }
        }
        out
    }

    fn search(&self, f: &Frame) -> Vec<View> {
        let view = View::whole(f);
        let data = view.numbers(f, 192, 192, (0.0, 1.0), false);
        let Some(got) = self.palm.run(&[1, 192, 192, 3], data) else {
            return Vec::new();
        };
        let (Some(boxes), Some(sure)) = (
            got.iter().find(|o| o.len() == 2016 * 18),
            got.iter().find(|o| o.len() == 2016),
        ) else {
            return Vec::new();
        };
        let mut found: Vec<(f32, View)> = Vec::new();
        for (i, &(ax, ay)) in self.places.iter().enumerate() {
            let sure = sigmoid(sure[i]);
            if sure < 0.5 {
                continue;
            }
            let b = &boxes[i * 18..i * 18 + 18];
            let at = |k: usize| view.to_picture(ax + b[k] / 192.0, ay + b[k + 1] / 192.0);
            let (cx, cy) = at(0);
            let angle = off_upright(at(4), at(8));
            let side = (b[2].max(b[3]) / 192.0 * view.w).max(1.0);
            // The palm is in the lower half of the hand: move up along it.
            let (s, c) = angle.sin_cos();
            found.push((
                sure,
                View {
                    cx: cx + s * side * 0.5,
                    cy: cy - c * side * 0.5,
                    w: side * 2.6,
                    h: side * 2.6,
                    angle,
                },
            ));
        }
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<View> = Vec::new();
        for (_, v) in found {
            if !out
                .iter()
                .any(|o| overlap((v.cx, v.cy, v.w, v.h), (o.cx, o.cy, o.w, o.h)) > 0.3)
            {
                out.push(v);
            }
        }
        out
    }

    fn points(&self, f: &Frame, view: View) -> Option<Hand> {
        let data = view.numbers(f, 224, 224, (0.0, 1.0), false);
        let got = self.net.run(&[1, 224, 224, 3], data)?;
        let [raw, sure, right, real] = <[Vec<f32>; 4]>::try_from(got).ok()?;
        let sure = *sure.first()?;
        if sure < 0.5 || raw.len() != 63 || real.len() != 63 {
            return None;
        }
        let (s, c) = view.angle.sin_cos();
        Some(Hand {
            points: raw
                .chunks_exact(3)
                .map(|p| {
                    let (x, y) = view.to_picture(p[0] / 224.0, p[1] / 224.0);
                    [x, y, p[2] / 224.0 * view.w]
                })
                .collect(),
            real: real
                .chunks_exact(3)
                .map(|p| [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]])
                .collect(),
            // The model was taught with mirrored pictures.
            right: *right.first()? < 0.5,
            sure,
        })
    }
}

/// Where the hand of this picture is looked for in the next one.
fn follow(h: &Hand) -> View {
    let p = &h.points;
    let mid = |a: usize, b: usize| ((p[a][0] + p[b][0]) / 2.0, (p[a][1] + p[b][1]) / 2.0);
    let knuckles = mid(5, 13);
    let to = ((knuckles.0 + p[9][0]) / 2.0, (knuckles.1 + p[9][1]) / 2.0);
    let angle = off_upright((p[0][0], p[0][1]), to);
    // The box around the hand, measured along its own direction.
    let (s, c) = angle.sin_cos();
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for q in p {
        let (x, y) = (q[0] * c + q[1] * s, -q[0] * s + q[1] * c);
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let side = (x1 - x0).max(y1 - y0).max(1.0) * 1.7;
    View {
        cx: mx * c - my * s,
        cy: mx * s + my * c,
        w: side,
        h: side,
        angle,
    }
}

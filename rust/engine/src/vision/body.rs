//! One body: 33 points from nose to feet. MediaPipe's pose model.

use std::path::Path;

use super::net::Net;
use super::sigmoid;
use super::view::{off_upright, View};
use crate::media::frame::Frame;

/// The points of a body, in MediaPipe's order (11 left shoulder, 12 right shoulder, …).
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    /// In pixels of the picture, and how sure it is that the point can be seen.
    pub points: Vec<([f32; 2], f32)>,
    /// In metres, around the middle of the hips; y points down.
    pub real: Vec<[f32; 3]>,
}

pub struct Bodies {
    net: Net,
    last: Option<View>,
}

impl Bodies {
    pub fn open(models: &Path) -> Result<Self, String> {
        Ok(Self {
            net: Net::open(models, "body_points.onnx")?,
            last: None,
        })
    }

    pub fn read(&mut self, f: &Frame) -> Option<Body> {
        let had = self.last.is_some();
        let view = self.last.take().unwrap_or_else(|| View::whole(f));
        let mut got = self.points(f, view);
        if got.is_none() && had {
            got = self.points(f, View::whole(f));
        }
        let (body, next) = got?;
        self.last = Some(next);
        Some(body)
    }

    fn points(&self, f: &Frame, view: View) -> Option<(Body, View)> {
        let data = view.numbers(f, 256, 256, (0.0, 1.0), false);
        let got = self.net.run(&[1, 256, 256, 3], data)?;
        let sure = *got.iter().find(|o| o.len() == 1)?.first()?;
        let raw = got.iter().find(|o| o.len() == 195)?;
        let real = got.iter().find(|o| o.len() == 117)?;
        if sure < 0.5 {
            return None;
        }
        let at = |i: usize| view.to_picture(raw[i * 5] / 256.0, raw[i * 5 + 1] / 256.0);
        let (s, c) = view.angle.sin_cos();
        let body = Body {
            points: (0..33)
                .map(|i| {
                    let (x, y) = at(i);
                    ([x, y], sigmoid(raw[i * 5 + 3]))
                })
                .collect(),
            real: real
                .chunks_exact(3)
                .take(33)
                .map(|p| [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]])
                .collect(),
        };
        // Two extra points say where the hips are and how big the whole person is.
        let (hips, edge) = (at(33), at(34));
        let side = 2.5 * (hips.0 - edge.0).hypot(hips.1 - edge.1);
        if side < 8.0 {
            return None;
        }
        Some((
            body,
            View {
                cx: hips.0,
                cy: hips.1,
                w: side,
                h: side,
                angle: off_upright(hips, edge),
            },
        ))
    }
}

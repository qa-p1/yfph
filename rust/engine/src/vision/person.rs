//! Which pixels belong to people, for backgrounds. MediaPipe's selfie model.

use std::path::Path;

use super::net::Net;
use super::view::View;
use crate::media::frame::Frame;

pub struct People {
    net: Net,
    w: usize,
    h: usize,
}

impl People {
    /// The wide model for pictures wider than high, else the square one.
    pub fn open(models: &Path, wide: bool) -> Result<Self, String> {
        let (name, w, h) = if wide {
            ("person_wide.onnx", 256, 144)
        } else {
            ("person.onnx", 256, 256)
        };
        Ok(Self {
            net: Net::open(models, name)?,
            w,
            h,
        })
    }

    pub fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// 0 for the room, 1 for a person, for every place of a `size()` picture.
    pub fn find(&self, f: &Frame) -> Option<Vec<f32>> {
        let all = View {
            w: f.width as f32,
            h: f.height as f32,
            ..View::whole(f)
        };
        let data = all.numbers(f, self.w, self.h, (0.0, 1.0), true);
        self.net
            .run(&[1, 3, self.h, self.w], data)?
            .into_iter()
            .next()
            .filter(|m| m.len() == self.w * self.h)
    }
}

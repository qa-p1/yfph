//! Looks at the person in front of the camera, and says how they stand.

use std::path::{Path, PathBuf};

use super::rig::{Pose, Seen};
use crate::media::frame::Frame;
use crate::vision::body::Bodies;
use crate::vision::face::Reader;
use crate::vision::hand::Hands;

/// What is followed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parts {
    pub face: bool,
    pub hands: bool,
    pub body: bool,
}

/// The models, which are only opened when they are needed.
pub struct Eyes {
    models: PathBuf,
    face: Option<Reader>,
    hands: Option<Hands>,
    body: Option<Bodies>,
}

fn open<'a, T>(
    slot: &'a mut Option<T>,
    models: &Path,
    how: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<&'a mut T, String> {
    if slot.is_none() {
        *slot = Some(how(models)?);
    }
    slot.as_mut().ok_or_else(String::new)
}

impl Eyes {
    pub fn new(models: PathBuf) -> Self {
        Self {
            models,
            face: None,
            hands: None,
            body: None,
        }
    }

    /// `None` while nobody is there.
    pub fn see(&mut self, f: &Frame, want: Parts) -> Result<Option<Pose>, String> {
        let dir = self.models.clone();
        // The models are asked at the same time, each on a processor of its own.
        let face = (want.face || want.hands)
            .then(|| open(&mut self.face, &dir, Reader::open))
            .transpose()?;
        let hands = want
            .hands
            .then(|| open(&mut self.hands, &dir, Hands::open))
            .transpose()?;
        let body = want
            .body
            .then(|| open(&mut self.body, &dir, Bodies::open))
            .transpose()?;
        let (face, hands, body) = std::thread::scope(|s| {
            let h = hands.map(|h| s.spawn(move || h.read(f, 2)));
            let b = body.map(|b| s.spawn(move || b.read(f)));
            let face = face.and_then(|r| {
                let face = r.read(f)?;
                let moves = if want.face { r.moves(&face) } else { None };
                Some((face, moves))
            });
            (
                face,
                h.and_then(|h| h.join().ok()).unwrap_or_default(),
                b.and_then(|b| b.join().ok()).flatten(),
            )
        });
        if face.is_none() && hands.is_empty() && body.is_none() {
            return Ok(None);
        }
        let seen = Seen {
            face: face.as_ref().map(|f| &f.0),
            moves: face.as_ref().and_then(|f| f.1.as_deref()),
            hands: &hands,
            body: body.as_ref(),
        };
        let mut p = Pose::of(&seen, (f.width, f.height));
        if !want.face {
            p.face = false;
            p.still_head();
        }
        Ok(Some(p))
    }
}

//! macOS CGEvent tablet proximity/pressure/tilt injection backend (D5).
use crate::pen::{PenEvent, PenRect, PenSink};

#[derive(Default)]
pub struct MacosPenSink {
    pub last: Option<PenEvent>,
}

impl PenSink for MacosPenSink {
    fn pen(&mut self, e: &PenEvent, _area: PenRect) {
        self.last = Some(*e);
    }
}

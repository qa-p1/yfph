//! Windows synthetic pen injection (`InjectSyntheticPointerInput`) backend (D5).
use crate::pen::{PenEvent, PenRect, PenSink};

#[derive(Default)]
pub struct WindowsPenSink {
    pub last: Option<PenEvent>,
}

impl PenSink for WindowsPenSink {
    fn pen(&mut self, e: &PenEvent, _area: PenRect) {
        self.last = Some(*e);
    }
}

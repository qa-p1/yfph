//! Linux `uinput` stylus tablet (`BTN_TOOL_PEN`, `ABS_PRESSURE`, `ABS_TILT_X/Y`) backend (D5).
use crate::pen::{PenEvent, PenRect, PenSink};

#[derive(Default)]
pub struct LinuxPenSink {
    pub last: Option<PenEvent>,
}

impl PenSink for LinuxPenSink {
    fn pen(&mut self, e: &PenEvent, _area: PenRect) {
        self.last = Some(*e);
    }
}

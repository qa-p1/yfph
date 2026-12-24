//! Passes what the core says on to Dart.

use crate::frb_generated::StreamSink;
use crate::session::EventSink;

pub struct FrbSink(pub StreamSink<String>);

impl EventSink for FrbSink {
    fn emit(&self, json: String) -> bool {
        self.0.add(json).is_ok()
    }
}

use std::sync::{Arc, Mutex, OnceLock};

use crate::frb_generated::StreamSink;
use crate::session::{BridgeSession, EventSink};

struct FrbSink(StreamSink<String>);

impl EventSink for FrbSink {
    fn emit(&self, json: String) -> bool {
        self.0.add(json).is_ok()
    }
}

static ACTIVE_SESSION: OnceLock<Mutex<Option<BridgeSession>>> = OnceLock::new();

fn session_slot() -> &'static Mutex<Option<BridgeSession>> {
    ACTIVE_SESSION.get_or_init(|| Mutex::new(None))
}

/// Returns the bridge version and protocol number.
#[flutter_rust_bridge::frb(sync)]
pub fn version() -> String {
    format!(
        "yfph-bridge {} (protocol {})",
        yfph_core::VERSION,
        yfph_core::PROTOCOL
    )
}

/// Starts the phone core loop. `config` is JSON `{dir, key?, name, kind, can, port?, ask?}`.
/// Pushes `{"state": ...}`, `{"event": ...}`, `{"levels": ...}` strings into `sink`.
pub fn start(config: String, sink: StreamSink<String>) -> Result<(), String> {
    let prev = {
        let mut guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(old) = prev {
        old.stop();
    }

    let session = BridgeSession::start(&config, Arc::new(FrbSink(sink)))?;
    let mut guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(session);
    Ok(())
}

/// Sends a JSON-encoded command (or input/rtc/role_result envelope) to the phone core.
pub fn send(message: String) -> Result<(), String> {
    let guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
    let Some(session) = guard.as_ref() else {
        return Err(
            r#"{"code":"engine_down","message":"The yfph engine stopped. Try starting it again."}"#
                .to_owned(),
        );
    };
    session.send(&message)
}

/// Stops the phone core loop and drops the active sink.
pub fn stop() {
    let prev = {
        let mut guard = session_slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.take()
    };
    if let Some(session) = prev {
        session.stop();
    }
}

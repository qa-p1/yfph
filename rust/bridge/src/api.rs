use crate::frb_generated::StreamSink;

/// Returns the bridge version and protocol number.
#[flutter_rust_bridge::frb(sync)]
pub fn version() -> String {
    format!(
        "yfph-bridge {} (protocol {})",
        yfph_core::VERSION,
        yfph_core::PROTOCOL
    )
}

/// Starts the phone core loop. Full link lifecycle is wired in L4.
pub fn start(_config: String, _sink: StreamSink<String>) -> Result<(), String> {
    Ok(())
}

/// Sends a JSON-encoded command to the phone core.
pub fn send(_message: String) -> Result<(), String> {
    Ok(())
}

/// Stops the phone core loop.
pub fn stop() {}

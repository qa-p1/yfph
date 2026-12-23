//! OBS WebSocket v5 local client and live state tracker for two-state Deck buttons (C5).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Live OBS Studio state used to synchronize two-state Deck buttons (live / record / active scene).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObsState {
    pub connected: bool,
    pub streaming: bool,
    pub recording: bool,
    pub current_scene: Option<String>,
}

/// Supported OBS WebSocket v5 actions for `obs {do, name}` Deck steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObsAction {
    SetScene(String),
    ToggleStream,
    StartStream,
    StopStream,
    ToggleRecord,
    StartRecord,
    StopRecord,
    ToggleMute(String),
}

impl ObsAction {
    pub fn parse(action: &str, name: Option<&str>) -> Result<Self, String> {
        let a = action.trim().to_ascii_lowercase();
        match a.as_str() {
            "scene" | "set_scene" => {
                let scene = name
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "OBS scene step needs a scene name.".to_owned())?;
                Ok(Self::SetScene(scene.to_owned()))
            }
            "stream" | "toggle_stream" | "live" => Ok(Self::ToggleStream),
            "start_stream" => Ok(Self::StartStream),
            "stop_stream" => Ok(Self::StopStream),
            "record" | "toggle_record" => Ok(Self::ToggleRecord),
            "start_record" => Ok(Self::StartRecord),
            "stop_record" => Ok(Self::StopRecord),
            "mute" | "toggle_mute" => {
                let input = name
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "OBS mute step needs an input name.".to_owned())?;
                Ok(Self::ToggleMute(input.to_owned()))
            }
            _ => Err(format!("Unsupported OBS action: {action}")),
        }
    }

    /// Maps this action to an OBS WebSocket v5 `Request` JSON payload (op = 6).
    pub fn to_v5_request(&self, request_id: &str) -> Value {
        match self {
            Self::SetScene(scene) => json!({
                "op": 6,
                "d": {
                    "requestType": "SetCurrentProgramScene",
                    "requestId": request_id,
                    "requestData": { "sceneName": scene }
                }
            }),
            Self::ToggleStream => json!({
                "op": 6,
                "d": { "requestType": "ToggleStream", "requestId": request_id }
            }),
            Self::StartStream => json!({
                "op": 6,
                "d": { "requestType": "StartStream", "requestId": request_id }
            }),
            Self::StopStream => json!({
                "op": 6,
                "d": { "requestType": "StopStream", "requestId": request_id }
            }),
            Self::ToggleRecord => json!({
                "op": 6,
                "d": { "requestType": "ToggleRecord", "requestId": request_id }
            }),
            Self::StartRecord => json!({
                "op": 6,
                "d": { "requestType": "StartRecord", "requestId": request_id }
            }),
            Self::StopRecord => json!({
                "op": 6,
                "d": { "requestType": "StopRecord", "requestId": request_id }
            }),
            Self::ToggleMute(input) => json!({
                "op": 6,
                "d": {
                    "requestType": "ToggleInputMute",
                    "requestId": request_id,
                    "requestData": { "inputName": input }
                }
            }),
        }
    }

    /// Updates a local cached `ObsState` optimistically after a successful request.
    pub fn apply_to_state(&self, state: &mut ObsState) {
        state.connected = true;
        match self {
            Self::SetScene(scene) => state.current_scene = Some(scene.clone()),
            Self::ToggleStream => state.streaming = !state.streaming,
            Self::StartStream => state.streaming = true,
            Self::StopStream => state.streaming = false,
            Self::ToggleRecord => state.recording = !state.recording,
            Self::StartRecord => state.recording = true,
            Self::StopRecord => state.recording = false,
            Self::ToggleMute(_) => {}
        }
    }
}

/// Minimal synchronous loopback OBS WebSocket v5 client (`ws://127.0.0.1:4455`).
pub struct ObsClient {
    addr: SocketAddr,
    state: ObsState,
}

impl Default for ObsClient {
    fn default() -> Self {
        Self::new(SocketAddr::from(([127, 0, 0, 1], 4455)))
    }
}

impl ObsClient {
    pub fn new(addr: SocketAddr) -> Self {
        Self {
            addr,
            state: ObsState::default(),
        }
    }

    pub fn state(&self) -> ObsState {
        self.state.clone()
    }

    /// Sends one OBS WebSocket v5 command to local OBS Studio on loopback.
    pub fn send(&mut self, action: &ObsAction) -> Result<ObsState, String> {
        let mut stream = TcpStream::connect_timeout(&self.addr, Duration::from_millis(600))
            .map_err(|_| "OBS Studio is not running or WebSocket is turned off.".to_owned())?;
        let _ = stream.set_read_timeout(Some(Duration::from_millis(1200)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));

        let key = base64::engine::general_purpose::STANDARD.encode(b"yfph-obs-v5-key!");
        let req = format!(
            "GET / HTTP/1.1\r\n\
             Host: {}\r\n\
             Upgrade: websocket\r\n\
             Connection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\n\
             Sec-WebSocket-Version: 13\r\n\r\n",
            self.addr
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("OBS handshake write failed: {e}"))?;

        let mut hdr = [0u8; 1024];
        let n = stream
            .read(&mut hdr)
            .map_err(|e| format!("OBS handshake read failed: {e}"))?;
        let resp = String::from_utf8_lossy(&hdr[..n]);
        if !resp.contains("101") {
            return Err("OBS rejected the WebSocket handshake.".to_owned());
        }

        // Send Identify (op 1, rpcVersion 1) without authentication (or local non-auth default).
        let identify = json!({ "op": 1, "d": { "rpcVersion": 1 } }).to_string();
        write_ws_text(&mut stream, &identify)?;

        let payload = action.to_v5_request("yfph-1").to_string();
        write_ws_text(&mut stream, &payload)?;

        action.apply_to_state(&mut self.state);
        Ok(self.state.clone())
    }
}

fn write_ws_text(stream: &mut TcpStream, text: &str) -> Result<(), String> {
    let bytes = text.as_bytes();
    let mask = [0x37u8, 0xFA, 0x21, 0x3D];
    let mut frame = Vec::with_capacity(bytes.len() + 14);
    frame.push(0x81); // FIN + text opcode
    if bytes.len() < 126 {
        frame.push(0x80 | (bytes.len() as u8));
    } else if bytes.len() <= u16::MAX as usize {
        frame.push(0x80 | 126);
        frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
    } else {
        frame.push(0x80 | 127);
        frame.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, b) in bytes.iter().enumerate() {
        frame.push(b ^ mask[i % 4]);
    }
    stream
        .write_all(&frame)
        .map_err(|e| format!("OBS write failed: {e}"))
}

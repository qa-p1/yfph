//! Talks to OBS Studio on this computer through its own WebSocket (version 5).
//!
//! The port and the password come from the settings that OBS itself keeps, so there is nothing to
//! type in. The person only turns the server on in OBS once.

use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tungstenite::{Message, WebSocket};

/// What OBS does right now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObsState {
    pub connected: bool,
    pub streaming: bool,
    pub recording: bool,
    /// Whole seconds since the stream or the recording began.
    #[serde(default)]
    pub stream_secs: u64,
    #[serde(default)]
    pub record_secs: u64,
    pub current_scene: Option<String>,
    #[serde(default)]
    pub scenes: Vec<String>,
    /// Things with sound that can be muted.
    #[serde(default)]
    pub inputs: Vec<String>,
}

/// What a step can do in OBS.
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
        let named = |what: &str| {
            name.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .ok_or_else(|| format!("Choose a {what} of OBS for this step."))
        };
        match action.trim() {
            "scene" => Ok(Self::SetScene(named("scene")?)),
            "stream" => Ok(Self::ToggleStream),
            "start_stream" => Ok(Self::StartStream),
            "stop_stream" => Ok(Self::StopStream),
            "record" => Ok(Self::ToggleRecord),
            "start_record" => Ok(Self::StartRecord),
            "stop_record" => Ok(Self::StopRecord),
            "mute" => Ok(Self::ToggleMute(named("sound")?)),
            _ => Err("Choose what OBS should do.".to_owned()),
        }
    }

    /// The name of the request in OBS, and what goes with it.
    fn request(&self) -> (&'static str, Value) {
        match self {
            Self::SetScene(s) => ("SetCurrentProgramScene", json!({ "sceneName": s })),
            Self::ToggleStream => ("ToggleStream", json!({})),
            Self::StartStream => ("StartStream", json!({})),
            Self::StopStream => ("StopStream", json!({})),
            Self::ToggleRecord => ("ToggleRecord", json!({})),
            Self::StartRecord => ("StartRecord", json!({})),
            Self::StopRecord => ("StopRecord", json!({})),
            Self::ToggleMute(s) => ("ToggleInputMute", json!({ "inputName": s })),
        }
    }

    /// What the state will be when it worked.
    pub fn apply_to_state(&self, state: &mut ObsState) {
        state.connected = true;
        match self {
            Self::SetScene(s) => state.current_scene = Some(s.clone()),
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

/// How the server of OBS is set up.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Server {
    #[serde(default, rename = "server_enabled")]
    on: bool,
    #[serde(default = "usual_port", rename = "server_port")]
    port: u16,
    #[serde(default, rename = "server_password")]
    password: String,
}

const fn usual_port() -> u16 {
    4455
}

const TURN_ON: &str = "Turn on the WebSocket server in OBS once: Tools, WebSocket Server Settings.";
const CLOSED: &str = "OBS is not open.";

/// Where OBS keeps the settings of its server.
fn settings_files() -> Vec<PathBuf> {
    let part = PathBuf::from("obs-studio/plugin_config/obs-websocket/config.json");
    let home = |k: &str| std::env::var_os(k).map(PathBuf::from);
    #[cfg(target_os = "windows")]
    let dirs = [home("APPDATA")];
    #[cfg(target_os = "macos")]
    let dirs = [home("HOME").map(|h| h.join("Library/Application Support"))];
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let dirs = [
        home("XDG_CONFIG_HOME").or_else(|| home("HOME").map(|h| h.join(".config"))),
        home("HOME").map(|h| h.join(".var/app/com.obsproject.Studio/config")),
    ];
    dirs.into_iter().flatten().map(|d| d.join(&part)).collect()
}

fn server() -> Option<Server> {
    settings_files()
        .iter()
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .find_map(|s| serde_json::from_str(&s).ok())
}

/// The answer to the question that OBS asks instead of taking the password itself.
fn answer(password: &str, salt: &str, challenge: &str) -> String {
    let b64 = base64::engine::general_purpose::STANDARD;
    let hash = |s: String| b64.encode(Sha256::digest(s.as_bytes()));
    hash(format!("{}{challenge}", hash(format!("{password}{salt}"))))
}

/// The line to OBS. It is opened when it is needed, and opened again after OBS was closed.
#[derive(Default)]
pub struct ObsClient {
    /// Only set in tests.
    fixed: Option<(SocketAddr, String)>,
    line: Option<WebSocket<TcpStream>>,
    state: ObsState,
    asked: u64,
    /// OBS is not looked for more often than every few seconds.
    missed: Option<Instant>,
}

impl ObsClient {
    /// A server at a known place.
    pub fn at(addr: SocketAddr, password: &str) -> Self {
        Self {
            fixed: Some((addr, password.to_owned())),
            ..Self::default()
        }
    }

    pub fn state(&self) -> ObsState {
        self.state.clone()
    }

    fn open(&mut self) -> Result<(), String> {
        let (addr, password) = match &self.fixed {
            Some(f) => f.clone(),
            None => {
                let s = server();
                if s.as_ref().is_some_and(|s| !s.on) {
                    return Err(TURN_ON.to_owned());
                }
                let (port, password) =
                    s.map_or((usual_port(), String::new()), |s| (s.port, s.password));
                (SocketAddr::from(([127, 0, 0, 1], port)), password)
            }
        };
        let tcp = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
            .map_err(|_| CLOSED.to_owned())?;
        let wait = Some(Duration::from_millis(1_500));
        let _ = tcp.set_read_timeout(wait);
        let _ = tcp.set_write_timeout(wait);
        let (mut line, _) = tungstenite::client(format!("ws://{addr}/"), tcp)
            .map_err(|_| "OBS did not answer.".to_owned())?;
        let hello = read(&mut line, 0)?;
        let mut identify = json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
        if let Some(a) = hello.get("authentication") {
            let part = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
            let got = answer(&password, part("salt"), part("challenge"));
            identify["authentication"] = json!(got);
        }
        write(&mut line, &json!({ "op": 1, "d": identify }))?;
        read(&mut line, 2).map_err(|_| "OBS did not accept its password.".to_owned())?;
        self.line = Some(line);
        Ok(())
    }

    /// Asks OBS something and waits for what it says.
    fn ask(&mut self, what: &str, with: &Value) -> Result<Value, String> {
        if self.line.is_none() {
            self.open()?;
        }
        self.asked += 1;
        let id = self.asked.to_string();
        let ask = json!({
            "op": 6,
            "d": { "requestType": what, "requestId": id, "requestData": with }
        });
        let Some(line) = self.line.as_mut() else {
            return Err(CLOSED.to_owned());
        };
        let got = write(line, &ask).and_then(|()| loop {
            let d = read(line, 7)?;
            if d["requestId"] == id.as_str() {
                break Ok(d);
            }
        });
        let d = match got {
            Ok(d) => d,
            Err(e) => {
                self.line = None;
                self.state = ObsState::default();
                return Err(e);
            }
        };
        if d["requestStatus"]["result"] == true {
            return Ok(d["responseData"].clone());
        }
        Err(match d["requestStatus"]["code"].as_u64() {
            Some(600) => "OBS does not have that any more.".to_owned(),
            // It already streams, or it does not.
            Some(500 | 501) => return Ok(Value::Null),
            _ => format!(
                "OBS said no: {}",
                d["requestStatus"]["comment"]
                    .as_str()
                    .unwrap_or("no reason")
            ),
        })
    }

    /// Does one thing. Errors are sentences for the person.
    pub fn send(&mut self, action: &ObsAction) -> Result<ObsState, String> {
        let (what, with) = action.request();
        // The line may be from before OBS was closed and opened again.
        let was_open = self.line.is_some();
        let mut got = self.ask(what, &with);
        if got.is_err() && was_open && self.line.is_none() {
            got = self.ask(what, &with);
        }
        got?;
        action.apply_to_state(&mut self.state);
        self.missed = None;
        Ok(self.state.clone())
    }

    /// Looks at what OBS does. An OBS that is closed is asked again after some seconds only.
    pub fn look(&mut self) -> Result<ObsState, String> {
        if let Some(t) = self.missed {
            if t.elapsed() < Duration::from_secs(4) {
                return Err(CLOSED.to_owned());
            }
        }
        let got = self.look_now();
        if let Err(e) = &got {
            self.missed = (self.line.is_none() && e == CLOSED).then(Instant::now);
            self.state = ObsState::default();
        }
        got
    }

    fn look_now(&mut self) -> Result<ObsState, String> {
        let none = json!({});
        let stream = self.ask("GetStreamStatus", &none)?;
        let record = self.ask("GetRecordStatus", &none)?;
        let scenes = self.ask("GetSceneList", &none)?;
        let inputs = self.ask("GetInputList", &none)?;
        let secs = |v: &Value| v["outputDuration"].as_f64().unwrap_or(0.0) as u64 / 1_000;
        let names = |v: &Value, k: &str| -> Vec<String> {
            v.as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x[k].as_str().map(str::to_owned))
                .collect()
        };
        // OBS lists the scenes from the bottom up.
        let mut all = names(&scenes["scenes"], "sceneName");
        all.reverse();
        self.state = ObsState {
            connected: true,
            streaming: stream["outputActive"] == true,
            recording: record["outputActive"] == true,
            stream_secs: secs(&stream),
            record_secs: secs(&record),
            current_scene: scenes["currentProgramSceneName"]
                .as_str()
                .map(str::to_owned),
            scenes: all,
            inputs: names(&inputs["inputs"], "inputName"),
        };
        Ok(self.state.clone())
    }
}

fn write(line: &mut WebSocket<TcpStream>, v: &Value) -> Result<(), String> {
    line.send(Message::text(v.to_string()))
        .map_err(|_| CLOSED.to_owned())
}

/// The next message of this kind.
fn read(line: &mut WebSocket<TcpStream>, op: u64) -> Result<Value, String> {
    loop {
        let m = line.read().map_err(|_| CLOSED.to_owned())?;
        let Message::Text(t) = m else {
            if m.is_close() {
                return Err(CLOSED.to_owned());
            }
            continue;
        };
        let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
        if v["op"] == op {
            return Ok(v["d"].clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small OBS that asks for a password.
    fn obs(password: &'static str, lines: usize) -> (SocketAddr, std::thread::JoinHandle<()>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let at = l.local_addr().expect("address");
        let t = std::thread::spawn(move || {
            let mut streaming = false;
            for _ in 0..lines {
                let (s, _) = l.accept().expect("line");
                let mut ws = tungstenite::accept(s).expect("websocket");
                let hello = json!({ "op": 0, "d": { "rpcVersion": 1,
                    "authentication": { "salt": "sea", "challenge": "why" } } });
                ws.send(Message::text(hello.to_string())).expect("hello");
                let mut n = 0;
                while let Ok(Message::Text(t)) = ws.read() {
                    let v: Value = serde_json::from_str(&t).expect("json");
                    if v["op"] == 1 {
                        if v["d"]["authentication"] != answer(password, "sea", "why") {
                            let _ = ws.close(None);
                            break;
                        }
                        let ok = json!({ "op": 2, "d": { "negotiatedRpcVersion": 1 } });
                        ws.send(Message::text(ok.to_string())).expect("identified");
                        continue;
                    }
                    let d = &v["d"];
                    let mut status = json!({ "result": true, "code": 100 });
                    let data = match d["requestType"].as_str().expect("type") {
                        "ToggleStream" => {
                            streaming = !streaming;
                            json!({ "outputActive": streaming })
                        }
                        "GetStreamStatus" => {
                            json!({ "outputActive": streaming, "outputDuration": 134_000 })
                        }
                        "GetRecordStatus" => {
                            json!({ "outputActive": false, "outputDuration": 0 })
                        }
                        "GetSceneList" => json!({ "currentProgramSceneName": "Game",
                            "scenes": [{ "sceneName": "Game" }, { "sceneName": "Camera" }] }),
                        "GetInputList" => json!({ "inputs": [{ "inputName": "Mic" }] }),
                        _ => {
                            status = json!({ "result": false, "code": 600, "comment": "gone" });
                            Value::Null
                        }
                    };
                    let a = json!({ "op": 7, "d": { "requestId": d["requestId"],
                        "requestStatus": status, "responseData": data } });
                    ws.send(Message::text(a.to_string())).expect("answer");
                    n += 1;
                    // OBS is closed after a while in the first line.
                    if lines > 1 && n == 6 {
                        break;
                    }
                }
            }
        });
        (at, t)
    }

    #[test]
    fn it_signs_in_acts_and_sees_what_obs_does() {
        let (at, t) = obs("secret", 1);
        let mut c = ObsClient::at(at, "secret");
        c.send(&ObsAction::ToggleStream).expect("stream");
        let s = c.look().expect("state");
        assert!(s.streaming && !s.recording);
        assert_eq!(s.stream_secs, 134);
        assert_eq!(s.current_scene.as_deref(), Some("Game"));
        assert_eq!(s.scenes, ["Camera", "Game"]);
        assert_eq!(s.inputs, ["Mic"]);
        let e = c
            .send(&ObsAction::SetScene("Old".into()))
            .expect_err("gone");
        assert_eq!(e, "OBS does not have that any more.");
        drop(c);
        t.join().expect("obs");
    }

    #[test]
    fn a_closed_obs_is_found_again() {
        let (at, t) = obs("secret", 2);
        let mut c = ObsClient::at(at, "secret");
        c.send(&ObsAction::ToggleStream).expect("stream");
        c.look().expect("state");
        // The line is gone after the sixth question.
        c.send(&ObsAction::ToggleStream).expect("last");
        c.send(&ObsAction::ToggleStream).expect("on a new line");
        assert!(c.look().expect("state").streaming);
        drop(c);
        t.join().expect("obs");
    }

    #[test]
    fn a_wrong_password_and_no_obs_are_said_plainly() {
        let (at, t) = obs("secret", 1);
        let e = ObsClient::at(at, "wrong").look().expect_err("refused");
        assert_eq!(e, "OBS did not accept its password.");
        t.join().expect("obs");
        let free = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let at = free.local_addr().expect("address");
        drop(free);
        let e = ObsClient::at(at, "").send(&ObsAction::StartStream);
        assert_eq!(e, Err(CLOSED.to_owned()));
    }
}

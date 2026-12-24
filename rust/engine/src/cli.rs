//! Command-line client for controlling a running yfph engine (K4).
//!
//! Exit codes:
//! - `0`: done
//! - `1`: failed (including ambiguous name match)
//! - `2`: wrong use
//! - `3`: yfph is not running

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::TcpStream;

use yfph_core::message::Command;
use yfph_core::model::{
    AppFailure, CoreState, Device, DeviceKind, FailureCode, LinkStatus, RoleId, RoleRun, RoleStatus,
};

use crate::ipc::{self, EngineInfo, ENGINE_JSON_FILE, IPC_KIND_JSON};

pub const EXIT_OK: i32 = 0;
pub const EXIT_FAILED: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_NOT_RUNNING: i32 = 3;

/// Result of resolving a case-insensitive name against a candidate list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchResult {
    Found(String),
    NotFound,
    Ambiguous(Vec<String>),
}

/// Case-insensitive matcher supporting exact match first, then unique substring match.
/// Returns `Ambiguous` listing all matching names when two or more match.
pub fn resolve_name<'a>(query: &str, candidates: &[(&'a str, &'a str)]) -> MatchResult {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return MatchResult::NotFound;
    }
    let exact: Vec<&(&str, &str)> = candidates
        .iter()
        .filter(|(id, name)| id.to_ascii_lowercase() == q || name.to_ascii_lowercase() == q)
        .collect();
    if exact.len() == 1 {
        return MatchResult::Found(exact[0].0.to_string());
    }
    if exact.len() > 1 {
        return MatchResult::Ambiguous(exact.iter().map(|(_, n)| (*n).to_string()).collect());
    }

    let partial: Vec<&(&str, &str)> = candidates
        .iter()
        .filter(|(id, name)| {
            id.to_ascii_lowercase().contains(&q) || name.to_ascii_lowercase().contains(&q)
        })
        .collect();
    match partial.len() {
        0 => MatchResult::NotFound,
        1 => MatchResult::Found(partial[0].0.to_string()),
        _ => MatchResult::Ambiguous(partial.iter().map(|(_, n)| (*n).to_string()).collect()),
    }
}

/// Parses a CLI role name (case-insensitive) into a `RoleId`.
pub fn parse_role(name: &str) -> Result<RoleId, String> {
    let name = match name.to_lowercase().as_str() {
        "webcam" => "camera",
        "microphone" => "mic",
        "document camera" => "scan",
        "second screen" => "screen",
        _ => name,
    };
    let candidates = [
        ("camera", "Camera"),
        ("mic", "Mic"),
        ("touchpad", "Touchpad"),
        ("keyboard", "Keyboard"),
        ("deck", "Deck"),
        ("slides", "Slides"),
        ("pc_sound", "PC sound"),
        ("phone_sound", "Phone sound"),
        ("screen", "Screen"),
        ("draw", "Draw"),
        ("gamepad", "Gamepad"),
        ("phone_screen", "Phone screen"),
        ("watch", "Watch"),
        ("scan", "Scan"),
        ("dictate", "Dictate"),
        ("pads", "Pads"),
        ("avatar", "Avatar"),
        ("media", "Media keys"),
        ("party", "Party"),
        ("remote", "Remote"),
        ("stream", "Stream"),
        ("wall", "Wall"),
        ("shoot", "Shoot"),
        ("access", "Access"),
    ];
    match resolve_name(name, &candidates) {
        MatchResult::Found(id) => serde_json::from_str::<RoleId>(&format!("\"{id}\""))
            .map_err(|_| format!("Unknown role: {name}")),
        MatchResult::NotFound => Err(format!("Unknown role: {name}")),
        MatchResult::Ambiguous(list) => Err(format!(
            "More than one role matches '{name}': {}",
            list.join(", ")
        )),
    }
}

/// Output captured by executing a CLI subcommand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOutcome {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CliOutcome {
    pub fn ok(stdout: impl Into<String>) -> Self {
        Self {
            code: EXIT_OK,
            stdout: stdout.into(),
            stderr: String::new(),
        }
    }

    pub fn err(code: i32, stderr: impl Into<String>) -> Self {
        Self {
            code,
            stdout: String::new(),
            stderr: stderr.into(),
        }
    }
}

/// How long the phone may take to turn something on. It may ask the person first.
const START_TIME: Duration = Duration::from_secs(20);

/// The way to a running engine.
struct Line {
    read: OwnedReadHalf,
    write: OwnedWriteHalf,
    /// What the engine said last.
    state: CoreState,
    asked: u64,
    /// How many states came.
    seen: u64,
}

fn gone() -> CliOutcome {
    CliOutcome::err(EXIT_NOT_RUNNING, "yfph is not running.")
}

async fn say(to: &mut OwnedWriteHalf, v: Value) -> Result<(), CliOutcome> {
    let bytes = serde_json::to_vec(&v).unwrap_or_default();
    ipc::write_ipc_frame(to, IPC_KIND_JSON, &bytes)
        .await
        .map_err(|_| gone())
}

async fn hear(from: &mut OwnedReadHalf) -> Result<Value, CliOutcome> {
    loop {
        let (kind, body) = ipc::read_ipc_frame(from).await.map_err(|_| gone())?;
        if kind == IPC_KIND_JSON {
            return Ok(serde_json::from_slice(&body).unwrap_or_default());
        }
    }
}

fn state_in(v: &Value) -> Result<Option<CoreState>, CliOutcome> {
    let Some(s) = v.get("state") else {
        return Ok(None);
    };
    serde_json::from_value(s.clone()).map(Some).map_err(|e| {
        let why = format!("The running yfph is another version: {e}");
        CliOutcome::err(EXIT_FAILED, why)
    })
}

impl Line {
    /// Reads the place and the key of the engine from `data_dir` and says hello.
    async fn open(data_dir: &Path) -> Result<Self, CliOutcome> {
        let raw = std::fs::read_to_string(data_dir.join(ENGINE_JSON_FILE)).map_err(|_| gone())?;
        let info: EngineInfo = serde_json::from_str(&raw).map_err(|_| gone())?;
        let stream = TcpStream::connect(("127.0.0.1", info.port))
            .await
            .map_err(|_| gone())?;
        let (mut read, mut write) = stream.into_split();
        say(&mut write, json!({ "token": info.token, "visit": true })).await?;
        loop {
            let v = hear(&mut read).await?;
            if let Some(state) = state_in(&v)? {
                return Ok(Self {
                    read,
                    write,
                    state,
                    asked: 0,
                    seen: 0,
                });
            }
        }
    }

    /// The next thing the engine says. A new state is kept.
    async fn next(&mut self) -> Result<Value, CliOutcome> {
        let v = hear(&mut self.read).await?;
        if let Some(state) = state_in(&v)? {
            self.state = state;
            self.seen += 1;
        }
        Ok(v)
    }

    /// Runs one command and waits for what the engine says to it.
    async fn run(&mut self, cmd: Command) -> Result<(), CliOutcome> {
        self.asked += 1;
        let id = self.asked;
        say(&mut self.write, json!({ "id": id, "cmd": cmd })).await?;
        loop {
            let v = self.next().await?;
            if v.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            return match v.get("error") {
                Some(e) => {
                    let e = serde_json::from_value::<AppFailure>(e.clone());
                    let e = e.unwrap_or_else(|_| AppFailure::of(FailureCode::Unknown));
                    Err(CliOutcome::err(EXIT_FAILED, e.message))
                }
                None => Ok(()),
            };
        }
    }

    /// The connected phone that can do this, first the one that is in use.
    fn phone_for(&self, role: RoleId) -> Result<Device, CliOutcome> {
        let here = self.state.devices.iter().filter(|d| {
            matches!(d.kind, DeviceKind::Android | DeviceKind::Ios)
                && d.link == LinkStatus::Connected
        });
        let mut able: Vec<&Device> = here
            .clone()
            .filter(|d| d.can.is_empty() || d.can.contains(&role))
            .collect();
        able.sort_by_key(|d| !d.active);
        match able.first() {
            Some(d) => Ok((*d).clone()),
            None if here.count() > 0 => Err(CliOutcome::err(
                EXIT_FAILED,
                "The connected phone cannot do that.",
            )),
            None => Err(CliOutcome::err(
                EXIT_FAILED,
                "No phone is connected. Open yfph on your phone.",
            )),
        }
    }

    fn role(&self, phone: &str, role: RoleId) -> Option<&RoleStatus> {
        self.state.roles.get(phone)?.get(&role)
    }

    /// The phones that do this now.
    fn doing(&self, role: RoleId) -> Vec<String> {
        let on = |m: &BTreeMap<RoleId, RoleStatus>| {
            m.get(&role)
                .is_some_and(|s| !matches!(s.run, RoleRun::Off | RoleRun::Failed))
        };
        let all = self.state.roles.iter();
        all.filter(|(_, m)| on(m)).map(|(p, _)| p.clone()).collect()
    }
}

async fn start(line: &mut Line, role: RoleId, name: &str) -> Result<String, CliOutcome> {
    let phone = line.phone_for(role)?;
    let before = line.seen;
    line.run(Command::StartRole {
        phone_id: phone.id.clone(),
        role,
        settings: serde_json::Map::new(),
    })
    .await?;
    let end = tokio::time::Instant::now() + START_TIME;
    loop {
        match line.role(&phone.id, role).map(|s| (s.run, &s.problem)) {
            Some((RoleRun::On, _)) => return Ok(format!("{name} is on, on {}", phone.name)),
            // Not the one from an earlier time.
            Some((RoleRun::Failed, why)) if line.seen > before => {
                let why = why.as_ref().map(|p| p.message.clone());
                let why = why.unwrap_or_else(|| format!("{} did not start it.", phone.name));
                return Err(CliOutcome::err(EXIT_FAILED, why));
            }
            _ => {}
        }
        match tokio::time::timeout_at(end, line.next()).await {
            Ok(v) => v?,
            Err(_) => {
                let why = format!("{} does not answer. Look at its screen.", phone.name);
                return Err(CliOutcome::err(EXIT_FAILED, why));
            }
        };
    }
}

async fn stop(line: &mut Line, role: RoleId, name: &str) -> Result<String, CliOutcome> {
    let on = line.doing(role);
    if on.is_empty() {
        return Ok(format!("{name} was not on"));
    }
    for phone_id in on {
        line.run(Command::StopRole { phone_id, role }).await?;
    }
    Ok(format!("{name} is off"))
}

/// The same as the hotkey: every phone that is a microphone now.
async fn mute(line: &mut Line, mode: &str) -> Result<String, CliOutcome> {
    let on = line.doing(RoleId::Mic);
    if on.is_empty() {
        let why = "No phone is your microphone now.";
        return Err(CliOutcome::err(EXIT_FAILED, why));
    }
    let is_muted = |p: &String| {
        let s = line.role(p, RoleId::Mic).map(|s| &s.settings);
        s.and_then(|s| s.get("muted")).and_then(Value::as_bool) == Some(true)
    };
    let muted = match mode {
        "--on" => true,
        "--off" => false,
        _ => !on.iter().all(is_muted),
    };
    for phone_id in on {
        line.run(Command::ChangeRole {
            phone_id,
            role: RoleId::Mic,
            settings: serde_json::Map::from_iter([("muted".to_owned(), json!(muted))]),
        })
        .await?;
    }
    Ok(if muted { "muted" } else { "unmuted" }.to_owned())
}

fn name_of(role: RoleId) -> String {
    let v = serde_json::to_value(role).unwrap_or_default();
    v.as_str().unwrap_or_default().to_owned()
}

fn status(s: &CoreState) -> String {
    let mut lines = vec![s.me.name.clone()];
    for d in &s.devices {
        let on: Vec<String> = s
            .roles
            .get(&d.id)
            .into_iter()
            .flatten()
            .filter(|(_, r)| r.run != RoleRun::Off)
            .map(|(id, r)| match r.run {
                RoleRun::On => name_of(*id),
                run => format!("{} ({})", name_of(*id), format!("{run:?}").to_lowercase()),
            })
            .collect();
        let link = match d.link {
            LinkStatus::Connected => "connected",
            LinkStatus::Connecting | LinkStatus::Reconnecting => "connecting",
            LinkStatus::Off | LinkStatus::Searching => "not here",
        };
        let on = if on.is_empty() {
            String::new()
        } else {
            format!(": {}", on.join(", "))
        };
        lines.push(format!("  {}, {link}{on}", d.name));
    }
    if s.devices.is_empty() {
        lines.push("  No device is added yet".to_owned());
    }
    lines.join("\n")
}

fn choose(what: &str, name: &str, all: &[(&str, &str)]) -> Result<String, CliOutcome> {
    match resolve_name(name, all) {
        MatchResult::Found(id) => Ok(id),
        MatchResult::NotFound => Err(CliOutcome::err(
            EXIT_FAILED,
            format!("There is no {what} called {name}."),
        )),
        MatchResult::Ambiguous(list) => Err(CliOutcome::err(
            EXIT_FAILED,
            format!("More than one {what} fits {name}: {}", list.join(", ")),
        )),
    }
}

/// Runs a CLI subcommand (`start`, `stop`, `preset`, `mute`, `deck`, `status`) against `data_dir`.
/// It says that something is done only when the engine said so.
pub async fn run_cli(data_dir: &Path, args: &[String]) -> CliOutcome {
    match run(data_dir, args).await {
        Ok(text) => CliOutcome::ok(text),
        Err(e) => e,
    }
}

async fn run(data_dir: &Path, args: &[String]) -> Result<String, CliOutcome> {
    let usage = |s: &str| CliOutcome::err(EXIT_USAGE, format!("Usage: yfph {s}"));
    let sub = args.first().map_or("", String::as_str);
    let word = args.get(1).map(String::as_str);
    match (sub, word) {
        ("status", _) => {
            let line = Line::open(data_dir).await?;
            Ok(if args.iter().any(|a| a == "--json") {
                serde_json::to_string_pretty(&line.state).unwrap_or_default()
            } else {
                status(&line.state)
            })
        }
        ("start" | "stop", Some(name)) => {
            let role = parse_role(name).map_err(|m| CliOutcome::err(EXIT_FAILED, m))?;
            let mut line = Line::open(data_dir).await?;
            if sub == "start" {
                start(&mut line, role, name).await
            } else {
                stop(&mut line, role, name).await
            }
        }
        ("start" | "stop", None) => Err(usage(&format!("{sub} <role>"))),
        ("preset", Some(name)) => {
            let mut line = Line::open(data_dir).await?;
            let all: Vec<(&str, &str)> = line
                .state
                .presets
                .iter()
                .map(|p| (p.id.as_str(), p.name.as_str()))
                .collect();
            let id = choose("preset", name, &all)?;
            let called = all.iter().find(|p| p.0 == id).map_or(name, |p| p.1);
            let done = format!("{called} is on");
            line.run(Command::StartPreset { id }).await?;
            Ok(done)
        }
        ("preset", None) => Err(usage("preset <name>")),
        ("deck", Some(name)) => {
            let mut line = Line::open(data_dir).await?;
            let all: Vec<(&str, &str)> = line
                .state
                .deck
                .pages
                .iter()
                .flat_map(|page| page.buttons.iter())
                .map(|b| (b.id.as_str(), b.label.as_str()))
                .collect();
            let id = choose("deck button", name, &all)?;
            let called = all.iter().find(|p| p.0 == id).map_or(name, |p| p.1);
            let done = format!("{called}: done");
            line.run(Command::RunButton { id, long: false }).await?;
            Ok(done)
        }
        ("deck", None) => Err(usage("deck <button>")),
        ("mute", None | Some("--toggle" | "--on" | "--off")) => {
            let mut line = Line::open(data_dir).await?;
            mute(&mut line, word.unwrap_or("--toggle")).await
        }
        ("mute", _) => Err(usage("mute [--toggle|--on|--off]")),
        _ => Err(usage("<start|stop|preset|mute|deck|status|check> [args]")),
    }
}

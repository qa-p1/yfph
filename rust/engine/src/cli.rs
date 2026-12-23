//! Command-line client for controlling a running yfph engine (K4).
//!
//! Exit codes:
//! - `0`: done
//! - `1`: failed (including ambiguous name match)
//! - `2`: wrong use
//! - `3`: yfph is not running

use std::path::Path;

use tokio::net::TcpStream;

use yfph_core::message::Command;
use yfph_core::model::{CoreState, DeviceKind, RoleId, RoleRun};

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

/// Connects to the running engine IPC described by `data_dir/engine.json`, authenticates
/// using framed IPC (`write_ipc_frame` / `read_ipc_frame`), fetches `CoreState`, and
/// optionally executes one `Command`.
async fn ipc_exchange(data_dir: &Path, command: Option<Command>) -> Result<CoreState, CliOutcome> {
    let info_path = data_dir.join(ENGINE_JSON_FILE);
    let raw = std::fs::read_to_string(&info_path)
        .map_err(|_| CliOutcome::err(EXIT_NOT_RUNNING, "yfph is not running."))?;
    let info: EngineInfo = serde_json::from_str(&raw)
        .map_err(|_| CliOutcome::err(EXIT_NOT_RUNNING, "yfph is not running."))?;

    let stream = TcpStream::connect(("127.0.0.1", info.port))
        .await
        .map_err(|_| CliOutcome::err(EXIT_NOT_RUNNING, "yfph is not running."))?;
    let (mut read_half, mut write_half) = stream.into_split();

    let auth = serde_json::to_vec(&serde_json::json!({ "token": info.token }))
        .map_err(|e| CliOutcome::err(EXIT_FAILED, format!("Auth encode failed: {e}")))?;
    ipc::write_ipc_frame(&mut write_half, IPC_KIND_JSON, &auth)
        .await
        .map_err(|e| CliOutcome::err(EXIT_FAILED, format!("Could not reach engine: {e}")))?;

    let (kind, body) = ipc::read_ipc_frame(&mut read_half)
        .await
        .map_err(|_| CliOutcome::err(EXIT_NOT_RUNNING, "yfph is not running."))?;
    if kind != IPC_KIND_JSON {
        return Err(CliOutcome::err(EXIT_FAILED, "Unexpected engine response."));
    }
    let val: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|e| CliOutcome::err(EXIT_FAILED, format!("Bad engine answer: {e}")))?;
    let state: CoreState = serde_json::from_value(val["state"].clone())
        .map_err(|e| CliOutcome::err(EXIT_FAILED, format!("Bad engine state: {e}")))?;

    if let Some(cmd) = command {
        let env = serde_json::to_vec(&serde_json::json!({ "cmd": cmd }))
            .map_err(|e| CliOutcome::err(EXIT_FAILED, format!("Could not encode command: {e}")))?;
        ipc::write_ipc_frame(&mut write_half, IPC_KIND_JSON, &env)
            .await
            .map_err(|e| CliOutcome::err(EXIT_FAILED, format!("Could not send command: {e}")))?;
    }

    Ok(state)
}

/// Runs a CLI subcommand (`start`, `stop`, `preset`, `mute`, `deck`, `status`) against `data_dir`.
pub async fn run_cli(data_dir: &Path, args: &[String]) -> CliOutcome {
    let Some(sub) = args.first().map(|s| s.as_str()) else {
        return CliOutcome::err(
            EXIT_USAGE,
            "Usage: yfph <start|stop|preset|mute|deck|status|check> [args]",
        );
    };

    match sub {
        "status" => {
            let want_json = args.iter().any(|a| a == "--json");
            let state = match ipc_exchange(data_dir, None).await {
                Ok(v) => v,
                Err(e) => return e,
            };
            if want_json {
                let text = serde_json::to_string_pretty(&state).unwrap_or_default();
                CliOutcome::ok(text)
            } else {
                let mut lines = vec![format!(
                    "{} ({} paired)",
                    state.me.name,
                    state.devices.len()
                )];
                for (dev, roles) in &state.roles {
                    for (role, st) in roles {
                        if st.run != RoleRun::Off {
                            lines.push(format!("  {dev}: {role:?} = {:?}", st.run));
                        }
                    }
                }
                CliOutcome::ok(lines.join("\n"))
            }
        }
        "start" | "stop" => {
            let Some(role_arg) = args.get(1) else {
                return CliOutcome::err(EXIT_USAGE, format!("Usage: yfph {sub} <role>"));
            };
            let role = match parse_role(role_arg) {
                Ok(r) => r,
                Err(msg) => return CliOutcome::err(EXIT_FAILED, msg),
            };
            let state = match ipc_exchange(data_dir, None).await {
                Ok(v) => v,
                Err(e) => return e,
            };
            let target_id = state
                .devices
                .iter()
                .find(|d| matches!(d.kind, DeviceKind::Android | DeviceKind::Ios))
                .map(|d| d.id.clone())
                .unwrap_or_else(|| state.me.id.clone());
            let cmd = if sub == "start" {
                Command::StartRole {
                    phone_id: target_id,
                    role,
                    settings: serde_json::Map::new(),
                }
            } else {
                Command::StopRole {
                    phone_id: target_id,
                    role,
                }
            };
            match ipc_exchange(data_dir, Some(cmd)).await {
                Ok(_) => CliOutcome::ok(format!("{sub} {role_arg}: ok")),
                Err(e) => e,
            }
        }
        "preset" => {
            let Some(name) = args.get(1) else {
                return CliOutcome::err(EXIT_USAGE, "Usage: yfph preset <name>");
            };
            let state = match ipc_exchange(data_dir, None).await {
                Ok(v) => v,
                Err(e) => return e,
            };
            let pairs: Vec<(&str, &str)> = state
                .presets
                .iter()
                .map(|p| (p.id.as_str(), p.name.as_str()))
                .collect();
            let id = match resolve_name(name, &pairs) {
                MatchResult::Found(id) => id,
                MatchResult::NotFound => {
                    return CliOutcome::err(EXIT_FAILED, format!("No preset named '{name}'."));
                }
                MatchResult::Ambiguous(list) => {
                    return CliOutcome::err(
                        EXIT_FAILED,
                        format!("More than one preset matches '{name}': {}", list.join(", ")),
                    );
                }
            };
            match ipc_exchange(data_dir, Some(Command::StartPreset { id: id.clone() })).await {
                Ok(_) => CliOutcome::ok(format!("preset {id}: ok")),
                Err(e) => e,
            }
        }
        "deck" => {
            let Some(name) = args.get(1) else {
                return CliOutcome::err(EXIT_USAGE, "Usage: yfph deck <button>");
            };
            let state = match ipc_exchange(data_dir, None).await {
                Ok(v) => v,
                Err(e) => return e,
            };
            let pairs: Vec<(&str, &str)> = state
                .deck
                .pages
                .iter()
                .flat_map(|page| page.buttons.iter())
                .map(|b| (b.id.as_str(), b.label.as_str()))
                .collect();
            let id = match resolve_name(name, &pairs) {
                MatchResult::Found(id) => id,
                MatchResult::NotFound => {
                    return CliOutcome::err(EXIT_FAILED, format!("No deck button named '{name}'."));
                }
                MatchResult::Ambiguous(list) => {
                    return CliOutcome::err(
                        EXIT_FAILED,
                        format!(
                            "More than one deck button matches '{name}': {}",
                            list.join(", ")
                        ),
                    );
                }
            };
            match ipc_exchange(
                data_dir,
                Some(Command::RunButton {
                    id: id.clone(),
                    long: false,
                }),
            )
            .await
            {
                Ok(_) => CliOutcome::ok(format!("deck {id}: ok")),
                Err(e) => e,
            }
        }
        "mute" => {
            let mode = args.get(1).map(|s| s.as_str()).unwrap_or("--toggle");
            if !matches!(mode, "--toggle" | "--on" | "--off") {
                return CliOutcome::err(EXIT_USAGE, "Usage: yfph mute [--toggle|--on|--off]");
            }
            let state = match ipc_exchange(data_dir, None).await {
                Ok(v) => v,
                Err(e) => return e,
            };
            let target_id = state
                .devices
                .iter()
                .find(|d| matches!(d.kind, DeviceKind::Android | DeviceKind::Ios))
                .map(|d| d.id.clone())
                .unwrap_or_else(|| state.me.id.clone());
            let currently_muted = state
                .roles
                .get(&target_id)
                .and_then(|m| m.get(&RoleId::Mic))
                .and_then(|s| s.settings.get("muted"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let next_muted = match mode {
                "--on" => true,
                "--off" => false,
                _ => !currently_muted,
            };
            let mut settings = serde_json::Map::new();
            settings.insert("muted".to_string(), serde_json::Value::Bool(next_muted));
            let cmd = Command::ChangeRole {
                phone_id: target_id,
                role: RoleId::Mic,
                settings,
            };
            match ipc_exchange(data_dir, Some(cmd)).await {
                Ok(_) => CliOutcome::ok(if next_muted { "muted" } else { "unmuted" }),
                Err(e) => e,
            }
        }
        _ => CliOutcome::err(EXIT_USAGE, format!("Unknown command: {sub}")),
    }
}

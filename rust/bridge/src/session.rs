use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::speaker::Speaker;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};
use yfph_core::error::CoreError;
use yfph_core::hub::{Hub, HubConfig, HubEvent};
use yfph_core::identity::Identity;
use yfph_core::message::{Command, Message};
use yfph_core::model::{
    built_in_presets, AppFailure, ByeReason, CoreEvent, CoreState, Deck, Device, DeviceId,
    DeviceKind, FailureCode, JsonMap, LinkStatus, Me, Preset, RoleId, RoleRun, RoleStatus,
};
use yfph_core::reconnect::Reconnector;
use yfph_core::roles::{RoleAction, RoleManager};

const PRESETS_FILE: &str = "presets.json";
/// There while the presets were changed and no computer has heard of it.
const PRESETS_CHANGED: &str = "presets.changed";
const SETTINGS_FILE: &str = "settings.json";
const ROLE_TICK_INTERVAL: Duration = Duration::from_millis(500);

/// Sink receiving JSON push strings matching `ipc.rs` push envelopes:
/// `{"state": ...}`, `{"event": ...}`, `{"levels": ...}`.
pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, json: String) -> bool;
}

/// JSON configuration passed from Flutter on phones to `api::start(config, sink)`.
#[derive(Debug, Clone, Deserialize)]
pub struct BridgeConfig {
    pub dir: String,
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub kind: DeviceKind,
    #[serde(default)]
    pub can: Vec<RoleId>,
    /// Optional 32-byte Curve25519 private key (base64url or standard base64).
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    pub ask: bool,
}

#[derive(Deserialize)]
struct RtcEnvelope {
    device_id: DeviceId,
    msg: Message,
}

#[derive(Deserialize)]
struct RoleResultEnvelope {
    device_id: DeviceId,
    role: RoleId,
    #[serde(default)]
    run: Option<RoleRun>,
    #[serde(default)]
    used_by: Option<String>,
    #[serde(default)]
    error: Option<AppFailure>,
}

#[derive(Deserialize)]
struct PhoneStatusEnvelope {
    #[serde(default)]
    battery: Option<u8>,
    #[serde(default)]
    charging: bool,
    #[serde(default)]
    hot: bool,
}

enum BridgeRequest {
    Command {
        req_id: Option<u64>,
        cmd: Command,
        reply: oneshot::Sender<Result<(), AppFailure>>,
    },
    Input(Message),
    Rtc(RtcEnvelope),
    RoleResult(RoleResultEnvelope),
    PhoneStatus(PhoneStatusEnvelope),
    Stop,
}

/// Phone-side bridge session running a Tokio runtime, `Hub`, `RoleManager`, and `Reconnector`s.
pub struct BridgeSession {
    req_tx: mpsc::UnboundedSender<BridgeRequest>,
    runtime: Option<tokio::runtime::Runtime>,
    speaker: Arc<Speaker>,
}

impl BridgeSession {
    /// Starts the phone bridge session from a JSON configuration string and an [`EventSink`].
    pub fn start(config_json: &str, sink: Arc<dyn EventSink>) -> Result<Self, String> {
        let cfg: BridgeConfig = serde_json::from_str(config_json)
            .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;

        let key_opt = match cfg.key.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(encoded) => Some(decode_key_32(encoded)?),
            None => None,
        };

        let speaker = Arc::new(Speaker::default());
        let heard = Arc::clone(&speaker);
        let dir = PathBuf::from(&cfg.dir);
        fs::create_dir_all(&dir)
            .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;

        let id = match cfg.id.clone().filter(|s| !s.trim().is_empty()) {
            Some(id) => id,
            None => {
                let probe = match key_opt {
                    Some(k) => Identity::from_key(
                        k,
                        Me {
                            id: String::new(),
                            name: cfg.name.clone(),
                            kind: cfg.kind,
                            can: cfg.can.clone(),
                        },
                    ),
                    None => Identity::load_or_create(&dir)
                        .map_err(|e| serialize_failure(&e.to_failure()))?,
                };
                if probe.me().id.is_empty() {
                    URL_SAFE_NO_PAD.encode(&probe.public()[..12])
                } else {
                    probe.me().id.clone()
                }
            }
        };

        let me = Me {
            id,
            name: cfg.name,
            kind: cfg.kind,
            can: cfg.can,
        };

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::EngineDown)))?;

        let (req_tx, req_rx) = mpsc::unbounded_channel();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

        runtime.spawn(async move {
            let hub_res = Hub::new(HubConfig {
                dir: dir.clone(),
                me,
                key: key_opt,
                port: cfg.port,
                ask: cfg.ask,
            })
            .await;

            let (hub, hub_rx) = match hub_res {
                Ok(v) => v,
                Err(err) => {
                    let _ = ready_tx.send(Err(serialize_failure(&err.to_failure())));
                    return;
                }
            };
            let hub = Arc::new(hub);
            let _ = ready_tx.send(Ok(()));

            run_phone_loop(dir, hub, hub_rx, req_rx, sink, heard).await;
        });

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                req_tx,
                runtime: Some(runtime),
                speaker,
            }),
            Ok(Err(err)) => {
                runtime.shutdown_background();
                Err(err)
            }
            Err(_) => {
                runtime.shutdown_background();
                Err(serialize_failure(&AppFailure::of(FailureCode::EngineDown)))
            }
        }
    }

    /// Parses and dispatches a JSON command or envelope from Flutter.
    ///
    /// Supports:
    /// - Bare `Command`: `{"t": "pair.link", ...}`
    /// - IPC-style command envelope: `{"id": 1, "cmd": {"t": ...}}`
    /// - Input event envelope: `{"input": {"t": "in.move", ...}}` (fire-and-forget)
    /// - RTC forward envelope: `{"rtc": {"device_id": "...", "msg": {...}}}` (fire-and-forget)
    /// - Local driver result: `{"role_result": {"device_id": "...", "role": "camera", "run": "on"}}`
    /// - Phone telemetry: `{"phone": {"battery": 90, "charging": true, "hot": false}}`
    pub fn send(&self, message: &str) -> Result<(), String> {
        let val: Value = serde_json::from_str(message)
            .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;

        if let Some(input_val) = val.get("input") {
            let msg: Message = serde_json::from_value(input_val.clone())
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;
            return self
                .req_tx
                .send(BridgeRequest::Input(msg))
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::EngineDown)));
        }

        if let Some(rtc_val) = val.get("rtc") {
            let env: RtcEnvelope = serde_json::from_value(rtc_val.clone())
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;
            return self
                .req_tx
                .send(BridgeRequest::Rtc(env))
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::EngineDown)));
        }

        if let Some(res_val) = val.get("role_result") {
            let env: RoleResultEnvelope = serde_json::from_value(res_val.clone())
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;
            return self
                .req_tx
                .send(BridgeRequest::RoleResult(env))
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::EngineDown)));
        }

        if let Some(phone_val) = val.get("phone") {
            let env: PhoneStatusEnvelope = serde_json::from_value(phone_val.clone())
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;
            return self
                .req_tx
                .send(BridgeRequest::PhoneStatus(env))
                .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::EngineDown)));
        }

        // Bare input message (`{"t": "in.move", ...}`) is also accepted fire-and-forget.
        if let Some(tag) = val.get("t").and_then(Value::as_str) {
            if tag.starts_with("in.") {
                let msg: Message = serde_json::from_value(val)
                    .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;
                return self
                    .req_tx
                    .send(BridgeRequest::Input(msg))
                    .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::EngineDown)));
            }
        }

        let (req_id, cmd_val) = if let Some(cmd) = val.get("cmd") {
            (val.get("id").and_then(Value::as_u64), cmd.clone())
        } else {
            (None, val)
        };

        let cmd: Command = serde_json::from_value(cmd_val)
            .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;

        let (reply_tx, reply_rx) = oneshot::channel();
        self.req_tx
            .send(BridgeRequest::Command {
                req_id,
                cmd,
                reply: reply_tx,
            })
            .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::EngineDown)))?;

        match reply_rx.blocking_recv() {
            Ok(Ok(())) => Ok(()),
            Ok(Err(failure)) => Err(serialize_failure(&failure)),
            Err(_) => Err(serialize_failure(&AppFailure::of(FailureCode::EngineDown))),
        }
    }

    /// This phone as one of several speakers.
    pub fn speaker(&self) -> Arc<Speaker> {
        Arc::clone(&self.speaker)
    }

    /// Stops the phone session and shuts down the background Tokio runtime.
    pub fn stop(mut self) {
        let _ = self.req_tx.send(BridgeRequest::Stop);
        if let Some(rt) = self.runtime.take() {
            rt.shutdown_timeout(Duration::from_secs(2));
        }
    }
}

impl Drop for BridgeSession {
    fn drop(&mut self) {
        let _ = self.req_tx.send(BridgeRequest::Stop);
        if let Some(rt) = self.runtime.take() {
            rt.shutdown_background();
        }
    }
}

struct PhoneState {
    core: CoreState,
    roles: RoleManager,
    connected: HashSet<DeviceId>,
    reconnectors: HashMap<DeviceId, Reconnector>,
}

async fn run_phone_loop(
    dir: PathBuf,
    hub: Arc<Hub>,
    mut hub_rx: mpsc::Receiver<HubEvent>,
    mut req_rx: mpsc::UnboundedReceiver<BridgeRequest>,
    sink: Arc<dyn EventSink>,
    speaker: Arc<Speaker>,
) {
    let presets: Vec<Preset> = if dir.join(PRESETS_FILE).exists() {
        load_json_or_default(&dir, PRESETS_FILE)
    } else {
        built_in_presets()
    };
    let settings: JsonMap = load_json_or_default(&dir, SETTINGS_FILE);
    let me = hub.identity().me();

    let initial_core = CoreState {
        me: Device {
            id: me.id.clone(),
            name: me.name.clone(),
            kind: me.kind,
            link: LinkStatus::Connected,
            active: true,
            battery: None,
            charging: false,
            hot: false,
            ping_ms: None,
            via: None,
            can: me.can.clone(),
            last_seen: None,
        },
        devices: trust_to_devices(&hub, &HashSet::new(), None, &[]),
        found: Vec::new(),
        offer: None,
        roles: Default::default(),
        deck: Deck::default(),
        presets,
        running_preset: None,
        computer: None,
        setup: Vec::new(),
        settings,
        problem: None,
    };

    let state = Arc::new(Mutex::new(PhoneState {
        core: initial_core.clone(),
        roles: RoleManager::new(),
        connected: HashSet::new(),
        reconnectors: HashMap::new(),
    }));

    // Push initial CoreState immediately upon start.
    emit_state(&sink, &initial_core);
    hub.set_prefer(prefer(&initial_core.settings));
    {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        for t in hub.trust_store().list() {
            keep_trying(&hub, &mut guard, &t.id);
        }
    }

    let mut role_tick = tokio::time::interval(ROLE_TICK_INTERVAL);
    role_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            maybe_req = req_rx.recv() => {
                let Some(req) = maybe_req else { break; };
                match req {
                    BridgeRequest::Stop => {
                        shutdown_phone(&hub, &state, &sink);
                        break;
                    }
                    BridgeRequest::Input(msg) => {
                        let target = {
                            let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            active_connected(&guard)
                        };
                        if let Some(peer) = target {
                            hub.send(&peer, msg);
                        }
                    }
                    BridgeRequest::Rtc(env) => {
                        hub.send(&env.device_id, env.msg);
                    }
                    BridgeRequest::PhoneStatus(ps) => {
                        let peers = {
                            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            guard.core.me.battery = ps.battery;
                            guard.core.me.charging = ps.charging;
                            guard.core.me.hot = ps.hot;
                            emit_state(&sink, &guard.core);
                            guard.connected.iter().cloned().collect::<Vec<_>>()
                        };
                        for peer in peers {
                            tell_about_phone(&hub, &state, &peer);
                        }
                    }
                    BridgeRequest::RoleResult(rr) => {
                        let actions = {
                            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                            let actions = if rr.run == Some(RoleRun::Paused) {
                                guard.roles.mark_paused(&rr.device_id, rr.role, rr.error)
                            } else if let Some(err) = rr.error {
                                guard.roles.mark_failed(&rr.device_id, rr.role, err)
                            } else if rr.run == Some(RoleRun::Off) {
                                guard.roles.on_remote_stop(&rr.device_id, rr.role)
                            } else {
                                guard.roles.mark_on(&rr.device_id, rr.role, rr.used_by)
                            };
                            guard.core.roles = seen_roles(&guard);
                            emit_state(&sink, &guard.core);
                            actions
                        };
                        dispatch_actions(&hub, &sink, actions);
                    }
                    BridgeRequest::Command { req_id, cmd, reply } => {
                        let is_quit = matches!(cmd, Command::Quit);
                        let res = handle_phone_command(&dir, &hub, &state, &sink, cmd).await;
                        if let Some(id) = req_id {
                            let reply_json = match &res {
                                Ok(()) => json!({ "id": id, "ok": true }),
                                Err(err) => json!({ "id": id, "error": err }),
                            };
                            if let Ok(s) = serde_json::to_string(&reply_json) {
                                let _ = sink.emit(s);
                            }
                        }
                        let _ = reply.send(res);
                        if is_quit {
                            break;
                        }
                    }
                }
            }
            maybe_ev = hub_rx.recv() => {
                let Some(ev) = maybe_ev else { break; };
                if let HubEvent::Message(from, Message::Sound { at, pcm }) = &ev {
                    if speaker.is_on() {
                        hub.watch_clock(from);
                        if let Some(off) = hub.clock_offset(from) {
                            speaker.hear(*at, pcm, off);
                        }
                    }
                    continue;
                }
                handle_phone_hub_event(&dir, &hub, &state, &sink, ev);
            }
            _ = role_tick.tick() => {
                let actions = {
                    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.tick(Instant::now());
                    if !actions.is_empty() {
                        guard.core.roles = seen_roles(&guard);
                        emit_state(&sink, &guard.core);
                    }
                    actions
                };
                dispatch_actions(&hub, &sink, actions);
            }
        }
    }

    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
    for (_, reconn) in guard.reconnectors.drain() {
        reconn.stop();
    }
}

async fn handle_phone_command(
    dir: &Path,
    hub: &Arc<Hub>,
    state: &Arc<Mutex<PhoneState>>,
    sink: &Arc<dyn EventSink>,
    cmd: Command,
) -> Result<(), AppFailure> {
    match cmd {
        Command::PairWithLink { link } => {
            let peer_id = hub.pair_link(&link).await.map_err(AppFailure::from)?;
            mark_connected(hub, state, sink, &peer_id);
            Ok(())
        }
        Command::PairWithCode { device, code } => {
            let peer_id = hub
                .pair_code(&device, &code)
                .await
                .map_err(AppFailure::from)?;
            mark_connected(hub, state, sink, &peer_id);
            Ok(())
        }
        Command::Seen { devices } => {
            for d in devices {
                let Some(mut t) = hub.trust_store().get(&d.id) else {
                    continue;
                };
                let known = d.addresses.iter().all(|a| t.last_addresses.contains(a));
                if !known || t.port != d.port {
                    // A computer gets a new address now and then. The new ones are tried first.
                    let old = std::mem::take(&mut t.last_addresses);
                    t.last_addresses = d.addresses;
                    t.last_addresses.extend(old);
                    let mut once = HashSet::new();
                    t.last_addresses.retain(|a| once.insert(a.clone()));
                    t.last_addresses.truncate(8);
                    t.port = d.port;
                    hub.trust_store().add(t);
                }
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                keep_trying(hub, &mut guard, &d.id);
            }
            Ok(())
        }
        Command::UseDevice { id } => {
            if hub.trust_store().get(&id).is_none() {
                return Err(AppFailure::of(FailureCode::NotFound));
            }
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.use_device(&id);
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            // Connect to the chosen computer if not already linked.
            let already_linked = {
                let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.connected.contains(&id)
            };
            if !already_linked {
                let _ = hub.connect(&id).await;
            }
            Ok(())
        }
        Command::RenameDevice { id, name } => {
            let trimmed = name.trim().to_owned();
            if trimmed.is_empty() {
                return Err(AppFailure::of(FailureCode::Unknown));
            }
            if !hub.trust_store().rename(&id, trimmed) {
                return Err(AppFailure::of(FailureCode::NotFound));
            }
            let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
            sync_state(hub, &mut guard, sink);
            Ok(())
        }
        Command::ForgetDevice { id } => {
            {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(reconn) = guard.reconnectors.remove(&id) {
                    reconn.stop();
                }
                guard.connected.remove(&id);
            }
            hub.forget(&id);
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.forget(&id);
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            Ok(())
        }
        Command::RingDevice { id } => {
            let linked = {
                let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.connected.contains(&id)
            };
            if !linked {
                return Err(AppFailure::of(FailureCode::LinkLost));
            }
            hub.send(&id, Message::Ring);
            Ok(())
        }
        Command::StartRole {
            phone_id,
            role,
            settings,
        } => {
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let peer = role_peer(&guard, &phone_id)?;
                let actions = guard
                    .roles
                    .start_here(&peer, role, settings, Instant::now());
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            Ok(())
        }
        Command::ChangeRole {
            phone_id,
            role,
            settings,
        } => {
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let peer = role_peer(&guard, &phone_id)?;
                let actions = guard.roles.on_remote_change(&peer, role, settings);
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            Ok(())
        }
        Command::StopRole { phone_id, role } => {
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let peer = role_peer(&guard, &phone_id)?;
                let actions = guard.roles.on_remote_stop(&peer, role);
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            Ok(())
        }
        Command::StopAll => {
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.stop_all();
                guard.core.running_preset = None;
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            Ok(())
        }
        Command::SaveDeck { deck } => {
            let target = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.core.deck = deck.clone();
                emit_state(sink, &guard.core);
                active_connected(&guard)
            };
            if let Some(peer) = target {
                hub.send(&peer, Message::DeckPut { deck });
            }
            Ok(())
        }
        Command::RunButton { id, long } => {
            let target = {
                let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                active_connected(&guard)
            };
            if let Some(peer) = target {
                hub.send(&peer, Message::DeckRun { id, long });
            }
            Ok(())
        }
        Command::SavePresets { list } => {
            write_json_atomic(dir, PRESETS_FILE, &list).map_err(AppFailure::from)?;
            let peers = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.core.presets = list.clone();
                emit_state(sink, &guard.core);
                guard.connected.iter().cloned().collect::<Vec<_>>()
            };
            if peers.is_empty() {
                let _ = fs::write(dir.join(PRESETS_CHANGED), b"");
            }
            for peer in peers {
                let presets = list.clone();
                hub.send(&peer, Message::PresetsPut { presets });
            }
            Ok(())
        }
        Command::StartPreset { id } => {
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let Some(preset) = guard.core.presets.iter().find(|p| p.id == id).cloned() else {
                    return Err(AppFailure::of(FailureCode::NotFound));
                };
                let target = active_connected(&guard);
                let Some(peer) = target else {
                    return Err(AppFailure::of(FailureCode::LinkLost));
                };
                let actions = guard
                    .roles
                    .start_preset(&peer, &preset.roles, true, Instant::now());
                guard.core.running_preset = Some(id);
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            Ok(())
        }
        Command::StopPreset => {
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.stop_preset();
                guard.core.running_preset = None;
                sync_state(hub, &mut guard, sink);
                actions
            };
            dispatch_actions(hub, sink, actions);
            Ok(())
        }
        Command::SaveSettings { map } => {
            let merged = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                for (k, v) in map {
                    guard.core.settings.insert(k, v);
                }
                emit_state(sink, &guard.core);
                guard.core.settings.clone()
            };
            hub.set_prefer(prefer(&merged));
            write_json_atomic(dir, SETTINGS_FILE, &merged).map_err(AppFailure::from)?;
            Ok(())
        }
        Command::Tell { to, topic, v } => {
            let to = {
                let guard = state.lock().unwrap_or_else(|e| e.into_inner());
                if to.is_empty() {
                    active_connected(&guard)
                } else {
                    guard.connected.contains(&to).then_some(to)
                }
            };
            let to = to.ok_or_else(|| AppFailure::of(FailureCode::LinkLost))?;
            hub.send(&to, Message::Tell { topic, v });
            Ok(())
        }
        Command::Quit => {
            shutdown_phone(hub, state, sink);
            Ok(())
        }
        Command::ShowPairing
        | Command::HidePairing
        | Command::RunSetup { .. }
        | Command::UndoSetup { .. }
        | Command::TestSetup { .. }
        | Command::SetVolume { .. } => Err(AppFailure::of(FailureCode::NotSupported)),
        Command::Unknown { tag, .. } => {
            log::debug!("ignoring unknown bridge command tag: {tag}");
            Ok(())
        }
    }
}

fn handle_phone_hub_event(
    dir: &Path,
    hub: &Arc<Hub>,
    state: &Arc<Mutex<PhoneState>>,
    sink: &Arc<dyn EventSink>,
    event: HubEvent,
) {
    match event {
        HubEvent::OfferUsed(_) => {}
        HubEvent::Linked(dev_id) => {
            let (actions, presets) = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.connected.insert(dev_id.clone());
                let mut actions = Vec::new();
                if guard.roles.active_device().is_none() {
                    actions.extend(guard.roles.use_device(&dev_id));
                }
                actions.extend(guard.roles.resume_here(&dev_id, Instant::now()));
                sync_state(hub, &mut guard, sink);
                (actions, guard.core.presets.clone())
            };
            dispatch_actions(hub, sink, actions);
            tell_about_phone(hub, state, &dev_id);
            // The computer has the presets. It hears of those that were changed without it.
            if dir.join(PRESETS_CHANGED).exists() {
                hub.send(&dev_id, Message::PresetsPut { presets });
                let _ = fs::remove_file(dir.join(PRESETS_CHANGED));
            }
        }
        HubEvent::Lost(dev_id) => {
            let actions = {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.connected.remove(&dev_id);
                let actions = guard.roles.on_link_lost(&dev_id);
                sync_state(hub, &mut guard, sink);

                keep_trying(hub, &mut guard, &dev_id);
                actions
            };
            dispatch_actions(hub, sink, actions);
        }
        HubEvent::Message(dev_id, msg) => match msg {
            Message::RoleStart { role, settings } => {
                let actions = {
                    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions =
                        guard
                            .roles
                            .on_remote_start(&dev_id, role, settings, Instant::now());
                    sync_state(hub, &mut guard, sink);
                    actions
                };
                dispatch_actions(hub, sink, actions);
            }
            Message::RoleChange { role, settings } => {
                let actions = {
                    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.on_remote_change(&dev_id, role, settings);
                    sync_state(hub, &mut guard, sink);
                    actions
                };
                dispatch_actions(hub, sink, actions);
            }
            Message::RoleStop { role } => {
                let actions = {
                    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.on_remote_stop(&dev_id, role);
                    sync_state(hub, &mut guard, sink);
                    actions
                };
                dispatch_actions(hub, sink, actions);
            }
            Message::RoleState {
                role,
                run,
                settings,
                used_by,
                problem,
            } => {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.roles.on_host_state(
                    &dev_id,
                    role,
                    RoleStatus {
                        run,
                        settings,
                        used_by,
                        problem,
                    },
                );
                sync_state(hub, &mut guard, sink);
            }
            msg @ (Message::RtcOffer { .. }
            | Message::RtcAnswer { .. }
            | Message::RtcIce { .. }
            | Message::RtcClose { .. }) => {
                emit_event(
                    sink,
                    &CoreEvent::RtcSignal {
                        device_id: dev_id,
                        msg,
                    },
                );
            }
            Message::Ring => emit_event(sink, &CoreEvent::RingRequest { from: dev_id }),
            Message::Tell { topic, v } => emit_event(
                sink,
                &CoreEvent::Told {
                    from: dev_id,
                    topic,
                    v,
                },
            ),
            Message::Toast { code } => emit_event(
                sink,
                &CoreEvent::Toast {
                    code,
                    message: None,
                },
            ),
            Message::Computer { info } => {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.core.computer = Some(info);
                emit_state(sink, &guard.core);
            }
            Message::DeckState { deck } | Message::DeckPut { deck } => {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.core.deck = deck;
                emit_state(sink, &guard.core);
            }
            Message::PresetsState { presets } | Message::PresetsPut { presets } => {
                let _ = write_json_atomic(dir, PRESETS_FILE, &presets);
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                guard.core.presets = presets;
                emit_state(sink, &guard.core);
            }
            Message::Levels { role, v } => {
                if let Ok(s) = serde_json::to_string(&json!({ "levels": { "role": role, "v": v } }))
                {
                    let _ = sink.emit(s);
                }
            }
            Message::Bye { why } => {
                let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
                if why == ByeReason::Forgotten {
                    if let Some(reconn) = guard.reconnectors.remove(&dev_id) {
                        reconn.stop();
                    }
                    hub.trust_store().remove(&dev_id);
                }
                guard.connected.remove(&dev_id);
                let actions = guard.roles.on_link_lost(&dev_id);
                sync_state(hub, &mut guard, sink);
                drop(guard);
                dispatch_actions(hub, sink, actions);
            }
            _ => {}
        },
    }
}

fn shutdown_phone(hub: &Arc<Hub>, state: &Arc<Mutex<PhoneState>>, sink: &Arc<dyn EventSink>) {
    let (actions, peers) = {
        let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
        for (_, reconn) in guard.reconnectors.drain() {
            reconn.stop();
        }
        let actions = guard.roles.stop_all();
        let peers: Vec<DeviceId> = guard.connected.iter().cloned().collect();
        (actions, peers)
    };
    dispatch_actions(hub, sink, actions);
    for peer in peers {
        hub.send(
            &peer,
            Message::Bye {
                why: ByeReason::Closing,
            },
        );
    }
}

fn mark_connected(
    hub: &Hub,
    state: &Mutex<PhoneState>,
    sink: &Arc<dyn EventSink>,
    peer_id: &DeviceId,
) {
    let mut guard = state.lock().unwrap_or_else(|e| e.into_inner());
    guard.connected.insert(peer_id.clone());
    if guard.roles.active_device().is_none() {
        let _ = guard.roles.use_device(peer_id);
    }
    sync_state(hub, &mut guard, sink);
}

fn sync_state(hub: &Hub, guard: &mut PhoneState, sink: &Arc<dyn EventSink>) {
    let active = guard.roles.active_device();
    guard.core.devices = trust_to_devices(hub, &guard.connected, active, &guard.core.devices);
    guard.core.roles = seen_roles(guard);
    emit_state(sink, &guard.core);
}

fn trust_to_devices(
    hub: &Hub,
    connected: &HashSet<DeviceId>,
    active: Option<&DeviceId>,
    previous: &[Device],
) -> Vec<Device> {
    hub.trust_store()
        .list()
        .into_iter()
        .map(|t| {
            let prev = previous.iter().find(|d| d.id == t.id);
            let is_conn = connected.contains(&t.id);
            let link = if is_conn {
                LinkStatus::Connected
            } else if prev.is_some_and(|p| p.link == LinkStatus::Connected) {
                LinkStatus::Reconnecting
            } else {
                LinkStatus::Off
            };
            Device {
                id: t.id.clone(),
                name: t.name,
                kind: t.kind,
                link,
                active: active.is_some_and(|a| a == &t.id),
                battery: None,
                charging: false,
                hot: false,
                ping_ms: None,
                via: is_conn.then(|| {
                    let cable = hub.over_cable(&t.id);
                    if cable { "USB" } else { "Wi-Fi" }.to_owned()
                }),
                can: hub.can_of(&t.id),
                last_seen: t.last_seen,
            }
        })
        .collect()
}

fn active_connected(st: &PhoneState) -> Option<DeviceId> {
    if let Some(active) = st.roles.active_device() {
        if st.connected.contains(active) {
            return Some(active.clone());
        }
    }
    st.connected.iter().next().cloned()
}

/// The app sees this phone's own roles under this phone's id, whichever computer they are for.
fn seen_roles(st: &PhoneState) -> BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>> {
    let mut all = st.roles.snapshot();
    let with = st
        .roles
        .active_device()
        .cloned()
        .or_else(|| st.connected.iter().next().cloned());
    if let Some(mine) = with.and_then(|id| all.get(&id).cloned()) {
        all.insert(st.core.me.id.clone(), mine);
    }
    all
}

/// The computer a command about "this phone" is meant for.
fn role_peer(st: &PhoneState, id: &DeviceId) -> Result<DeviceId, AppFailure> {
    if *id != st.core.me.id {
        return Ok(id.clone());
    }
    active_connected(st).ok_or_else(|| AppFailure::of(FailureCode::LinkLost))
}

/// The battery, the heat, and whether a cable joins the two.
fn tell_about_phone(hub: &Hub, state: &Mutex<PhoneState>, to: &DeviceId) {
    let guard = state.lock().unwrap_or_else(|e| e.into_inner());
    let me = &guard.core.me;
    let msg = Message::Phone {
        battery: me.battery,
        charging: me.charging,
        hot: me.hot,
        cable: hub.over_cable(to),
    };
    drop(guard);
    hub.send(to, msg);
}

/// Connects to a known computer as soon as it can be reached, unless the person does not want that.
fn keep_trying(hub: &Arc<Hub>, guard: &mut PhoneState, id: &DeviceId) {
    let wanted = guard
        .core
        .settings
        .get("reconnect")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    if !wanted || guard.connected.contains(id) {
        return;
    }
    // Over a cable an Android phone needs no address.
    let cable = guard.core.me.kind == DeviceKind::Android;
    if hub
        .trust_store()
        .get(id)
        .is_none_or(|t| t.last_addresses.is_empty() && !cable)
    {
        return;
    }
    if let Some(r) = guard.reconnectors.get(id) {
        r.kick();
        return;
    }
    let (hub, dev) = (Arc::clone(hub), id.clone());
    let r = Reconnector::start(move || {
        let (hub, id) = (Arc::clone(&hub), dev.clone());
        async move { hub.connect(&id).await.is_ok() }
    });
    guard.reconnectors.insert(id.clone(), r);
}

fn prefer(settings: &JsonMap) -> yfph_core::hub::Prefer {
    yfph_core::hub::Prefer::from_setting(settings.get("prefer").and_then(|v| v.as_str()))
}

/// Sends what goes to the computer, and tells the app what to do with its own hardware:
/// `{"local": {"do": "start" | "change" | "stop", "device_id", "role", "settings"}}`.
fn dispatch_actions(hub: &Hub, sink: &Arc<dyn EventSink>, actions: Vec<RoleAction>) {
    for action in actions {
        let (what, device_id, role, settings) = match action {
            RoleAction::Send { to, msg } => {
                hub.send(&to, msg);
                continue;
            }
            RoleAction::StartLocal {
                device_id,
                role,
                settings,
            } => ("start", device_id, role, settings),
            RoleAction::ChangeLocal {
                device_id,
                role,
                settings,
            } => ("change", device_id, role, settings),
            RoleAction::StopLocal { device_id, role } => ("stop", device_id, role, JsonMap::new()),
        };
        if let Ok(s) = serde_json::to_string(&json!({
            "local": { "do": what, "device_id": device_id, "role": role, "settings": settings }
        })) {
            let _ = sink.emit(s);
        }
    }
}

fn emit_state(sink: &Arc<dyn EventSink>, state: &CoreState) {
    if let Ok(s) = serde_json::to_string(&json!({ "state": state })) {
        let _ = sink.emit(s);
    }
}

fn emit_event(sink: &Arc<dyn EventSink>, event: &CoreEvent) {
    if let Ok(s) = serde_json::to_string(&json!({ "event": event })) {
        let _ = sink.emit(s);
    }
}

fn decode_key_32(encoded: &str) -> Result<[u8; 32], String> {
    let raw = URL_SAFE_NO_PAD
        .decode(encoded.trim().as_bytes())
        .or_else(|_| STANDARD.decode(encoded.trim().as_bytes()))
        .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))?;
    raw.try_into()
        .map_err(|_| serialize_failure(&AppFailure::of(FailureCode::Unknown)))
}

fn serialize_failure(f: &AppFailure) -> String {
    serde_json::to_string(f).unwrap_or_else(|_| {
        r#"{"code":"unknown","message":"Something went wrong. Try again."}"#.to_owned()
    })
}

fn load_json_or_default<T: DeserializeOwned + Default>(dir: &Path, filename: &str) -> T {
    let path = dir.join(filename);
    if !path.exists() {
        return T::default();
    }
    match fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<T>(&raw).ok())
    {
        Some(v) => v,
        None => {
            let broken = dir.join(format!("{filename}.broken"));
            let _ = fs::rename(&path, &broken);
            T::default()
        }
    }
}

fn write_json_atomic<T: Serialize>(dir: &Path, filename: &str, value: &T) -> Result<(), CoreError> {
    fs::create_dir_all(dir)?;
    let data = serde_json::to_vec_pretty(value)?;
    let tmp = dir.join(format!("{filename}.tmp"));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&data)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, dir.join(filename))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::{SystemTime, UNIX_EPOCH};
    use yfph_core::offer::Offer;

    struct ChannelSink(std::sync::mpsc::Sender<String>);

    impl EventSink for ChannelSink {
        fn emit(&self, json: String) -> bool {
            self.0.send(json).is_ok()
        }
    }

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("yfph_bridge_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    #[test]
    fn bridge_session_emits_initial_state_pairs_and_forwards_commands() {
        let phone_dir = temp_dir("phone");
        let pc_dir = temp_dir("pc");

        // Spin up a peer PC Hub on a temporary runtime.
        let pc_rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("pc rt");
        let (pc_hub, mut pc_ev, link) = pc_rt.block_on(async {
            let (hub, ev) = Hub::new(HubConfig {
                dir: pc_dir.clone(),
                me: Me {
                    id: "pc-1".into(),
                    name: "Desk PC".into(),
                    kind: DeviceKind::Linux,
                    can: vec![RoleId::Camera, RoleId::Mic],
                },
                key: None,
                port: Some(0),
                ask: false,
            })
            .await
            .expect("pc hub");
            let port = hub.listen().await.expect("listen");
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_secs();
            let offer = Offer::new(
                hub.identity().me(),
                hub.identity().public(),
                vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
                port,
                now,
            );
            hub.set_offer(offer.clone());
            (hub, ev, offer.link())
        });

        let (tx, rx) = std::sync::mpsc::channel();
        let cfg = json!({
            "dir": phone_dir.to_string_lossy(),
            "id": "phone-1",
            "name": "Pixel",
            "kind": "android",
            "can": ["camera", "mic", "touchpad"]
        });

        let session = BridgeSession::start(&cfg.to_string(), Arc::new(ChannelSink(tx)))
            .expect("start bridge session");

        // Initial state push arrives immediately with `{"state": ...}` schema.
        let first = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("initial state push");
        let first_val: Value = serde_json::from_str(&first).expect("valid json");
        assert_eq!(first_val["state"]["me"]["id"], "phone-1");

        // Pair via bare Command JSON.
        let pair_cmd = json!({ "t": "pair.link", "link": link });
        session
            .send(&pair_cmd.to_string())
            .expect("pair via bridge");

        // Send an input event fire-and-forget and verify PC Hub receives it.
        let move_env = json!({ "input": { "t": "in.move", "dx": 5.0, "dy": -2.5 } });
        session.send(&move_env.to_string()).expect("send input");

        let received = pc_rt.block_on(async {
            tokio::time::timeout(Duration::from_secs(3), async {
                loop {
                    if let Some(HubEvent::Message(_, msg @ Message::InMove { .. })) =
                        pc_ev.recv().await
                    {
                        return msg;
                    }
                }
            })
            .await
            .expect("pc receives in.move")
        });
        assert_eq!(received, Message::InMove { dx: 5.0, dy: -2.5 });

        // PC rings phone -> bridge pushes `{"event": {"t": "ring", "from": "pc-1"}}`.
        pc_hub.send(&"phone-1".into(), Message::Ring);
        let mut saw_ring = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if let Ok(raw) = rx.recv_timeout(Duration::from_millis(200)) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    if v.get("event")
                        .and_then(|e| e.get("t"))
                        .and_then(Value::as_str)
                        == Some("ring")
                    {
                        saw_ring = true;
                        break;
                    }
                }
            }
        }
        assert!(saw_ring, "bridge did not push ring CoreEvent");

        session.stop();
        drop(pc_hub);
        pc_rt.shutdown_background();
        let _ = fs::remove_dir_all(&phone_dir);
        let _ = fs::remove_dir_all(&pc_dir);
    }
}

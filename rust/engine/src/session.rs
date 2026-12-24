use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use yfph_core::error::CoreError;
use yfph_core::hub::{Hub, HubConfig, HubEvent};
use yfph_core::message::{Command, Message};
use yfph_core::model::{
    built_in_deck, built_in_presets, AppFailure, ByeReason, ComputerInfo, CoreEvent, CoreState,
    Deck, Device, DeviceId, DeviceKind, FailureCode, JsonMap, LinkStatus, Me, PairOffer, Preset,
    RoleId, RoleRun, RoleStatus, SetupItem, SetupState,
};
use yfph_core::offer::{Offer, OFFER_TTL_SECS};
use yfph_core::reconnect::Reconnector;
use yfph_core::roles::{RoleAction, RoleManager};

use crate::apps::current_front_app;
use crate::deck::{DeckActionHost, DeckRunOutcome, DeckRunner, SystemDeckHost};
use crate::discovery::Announcer;
use crate::features::{
    access, auto, avatar, clip, deck, dictate, edge, files, guard, home, keys, look, pads, party,
    pc, phone, scan, screens, shoot, slides, sound, tv, wall, Feature, Features, Press, Run, Talk,
    TypeText,
};
use crate::input::{is_input_role, system_input, InputSink, Pen, RecordingInput};
use crate::media::host::{HostOut, MediaHost, Parts};
use crate::media::screen::Place;
use crate::setup::{all_setups, Setup};

const DECK_FILE: &str = "deck.json";
const PRESETS_FILE: &str = "presets.json";
const SETTINGS_FILE: &str = "settings.json";
const ROLE_TICK_INTERVAL: Duration = Duration::from_millis(500);
const FRONT_APP_POLL_INTERVAL: Duration = Duration::from_millis(500);

/// Audio level meter update pushed to clients watching a role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LevelsPush {
    pub role: RoleId,
    pub v: Vec<f64>,
}

/// Live RGBA preview frame pushed to clients watching `device_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewFrame {
    pub device_id: DeviceId,
    pub width: u16,
    pub height: u16,
    pub rgba: Vec<u8>,
}

/// Configuration for starting an engine [`Session`].
#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub dir: PathBuf,
    pub me: Me,
    pub key: Option<[u8; 32]>,
    pub port: Option<u16>,
    pub ask: bool,
    pub announce: bool,
}

struct SessionInner {
    dir: PathBuf,
    hub: Arc<Hub>,
    announcer: Mutex<Option<Announcer>>,
    input: Arc<Mutex<Box<dyn InputSink>>>,
    setups: Vec<Box<dyn Setup>>,
    deck_runner: Arc<DeckRunner>,
    state: Mutex<SessionState>,
    state_tx: watch::Sender<CoreState>,
    event_tx: broadcast::Sender<CoreEvent>,
    levels_tx: broadcast::Sender<LevelsPush>,
    preview_tx: broadcast::Sender<PreviewFrame>,
    quit_tx: watch::Sender<bool>,
    offer_timer: Mutex<Option<JoinHandle<()>>>,
    bg_tasks: Mutex<Vec<JoinHandle<()>>>,
    media: Option<Arc<MediaHost>>,
    to_media: mpsc::UnboundedSender<ToMedia>,
    features: Features,
}

/// What the media host must hear about, in the order it happened.
enum ToMedia {
    Roles(BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>>),
    Rtc(DeviceId, Message),
    Lost(DeviceId),
}

/// What the media host found out. Handled on a task of its own, because the host must never wait
/// for the session.
enum FromMedia {
    Send(DeviceId, Message),
    Note(DeviceId, RoleId, Option<String>, Option<AppFailure>),
    Change(DeviceId, RoleId, JsonMap),
    Notice(String),
}

struct SessionOut {
    tx: mpsc::UnboundedSender<FromMedia>,
    levels: broadcast::Sender<LevelsPush>,
    preview: broadcast::Sender<PreviewFrame>,
}

impl HostOut for SessionOut {
    fn send(&self, to: &DeviceId, msg: Message) {
        let _ = self.tx.send(FromMedia::Send(to.clone(), msg));
    }
    fn note(
        &self,
        id: &DeviceId,
        role: RoleId,
        used_by: Option<String>,
        problem: Option<AppFailure>,
    ) {
        let _ = self
            .tx
            .send(FromMedia::Note(id.clone(), role, used_by, problem));
    }
    fn levels(&self, role: RoleId, v: Vec<f64>) {
        let _ = self.levels.send(LevelsPush { role, v });
    }
    fn preview(&self, f: PreviewFrame) {
        let _ = self.preview.send(f);
    }
    fn change(&self, id: &DeviceId, role: RoleId, settings: JsonMap) {
        let _ = self.tx.send(FromMedia::Change(id.clone(), role, settings));
    }
    fn notice(&self, text: String) {
        let _ = self.tx.send(FromMedia::Notice(text));
    }
}

struct SessionState {
    core: CoreState,
    roles: RoleManager,
    connected: HashSet<DeviceId>,
    reconnectors: HashMap<DeviceId, Reconnector>,
}

/// Owns the engine's `Hub`, `Announcer`, `RoleManager`, `Reconnector`s, `InputSink`, `DeckRunner`,
/// `Setup` tasks, persisted JSON stores, and broadcasts `CoreState`, `CoreEvent`, audio levels,
/// and preview frames.
pub struct Session {
    inner: Arc<SessionInner>,
}

impl Session {
    /// Starts a new [`Session`] using native OS input, setup, and deck host implementations.
    pub async fn start(cfg: SessionConfig) -> Result<Arc<Self>, CoreError> {
        let mut parts = crate::parts::system_parts();
        let cables = crate::usb::Cables::default();
        parts.peer.cable = Some(cables.door());
        let me = Self::start_with_parts(cfg, None, None, None, Some(parts)).await?;
        cables.follow(crate::usb::ADB, me.local_port());
        Ok(me)
    }

    /// Starts a new [`Session`] with optional injected backends (e.g. `RecordingInput` in tests).
    pub async fn start_with_backends(
        cfg: SessionConfig,
        input_override: Option<Box<dyn InputSink>>,
        deck_host_override: Option<Arc<dyn DeckActionHost>>,
        setups_override: Option<Vec<Box<dyn Setup>>>,
    ) -> Result<Arc<Self>, CoreError> {
        Self::start_with_parts(
            cfg,
            input_override,
            deck_host_override,
            setups_override,
            None,
        )
        .await
    }

    /// Starts a new [`Session`]. Without `parts` there is no camera, microphone or sound.
    pub async fn start_with_parts(
        cfg: SessionConfig,
        input_override: Option<Box<dyn InputSink>>,
        deck_host_override: Option<Arc<dyn DeckActionHost>>,
        setups_override: Option<Vec<Box<dyn Setup>>>,
        parts: Option<Parts>,
    ) -> Result<Arc<Self>, CoreError> {
        fs::create_dir_all(&cfg.dir)?;

        let (hub, hub_rx) = Hub::new(HubConfig {
            dir: cfg.dir.clone(),
            me: cfg.me.clone(),
            key: cfg.key,
            port: cfg.port,
            ask: cfg.ask,
        })
        .await?;
        let hub = Arc::new(hub);
        let port = hub.listen().await?;

        let announcer = if cfg.announce {
            match Announcer::start(hub.identity().me().clone(), port) {
                Ok(a) => Some(a),
                Err(err) => {
                    log::warn!("mDNS announcer unavailable: {err}");
                    None
                }
            }
        } else {
            None
        };

        let first = |file: &str| !cfg.dir.join(file).exists();
        let deck: Deck = if first(DECK_FILE) && hub.identity().me().kind.is_computer() {
            built_in_deck(cfg!(target_os = "macos"))
        } else {
            load_json_or_default(&cfg.dir, DECK_FILE)
        };
        let presets: Vec<Preset> = if first(PRESETS_FILE) {
            built_in_presets()
        } else {
            load_json_or_default(&cfg.dir, PRESETS_FILE)
        };
        let settings: JsonMap = load_json_or_default(&cfg.dir, SETTINGS_FILE);
        follow_settings(&settings);

        let me_info = hub.identity().me();
        let me_device = Device {
            id: me_info.id.clone(),
            name: me_info.name.clone(),
            kind: me_info.kind,
            link: LinkStatus::Connected,
            active: true,
            battery: None,
            charging: false,
            hot: false,
            ping_ms: None,
            via: None,
            can: me_info.can.clone(),
            last_seen: None,
        };

        let setups = setups_override.unwrap_or_else(|| {
            if me_info.kind.is_computer() {
                all_setups()
            } else {
                Vec::new()
            }
        });
        let setup_items: Vec<SetupItem> = setups.iter().map(|s| s.to_item()).collect();

        let input_sink: Box<dyn InputSink> = match input_override {
            Some(sink) => sink,
            None => match system_input() {
                Ok(sink) => sink,
                Err(_) => Box::new(RecordingInput::new()),
            },
        };
        let input = Arc::new(Mutex::new(input_sink));
        let system_host = Arc::new(SystemDeckHost::new());
        let deck_host = deck_host_override.unwrap_or_else(|| Arc::clone(&system_host) as _);
        let deck_runner = Arc::new(DeckRunner::new(deck.clone(), Arc::clone(&input), deck_host));

        let devices = devices_from_trust(&hub, &HashSet::new(), None, &[]);
        let computer = me_info.kind.is_computer().then(ComputerInfo::default);

        let core = CoreState {
            me: me_device,
            devices,
            found: Vec::new(),
            offer: None,
            roles: Default::default(),
            deck,
            presets,
            running_preset: None,
            computer,
            setup: setup_items,
            settings,
            problem: None,
        };

        let (state_tx, _) = watch::channel(core.clone());
        let (event_tx, _) = broadcast::channel(256);
        let (levels_tx, _) = broadcast::channel(128);
        let (preview_tx, _) = broadcast::channel(32);
        let (quit_tx, _) = watch::channel(false);

        let is_computer = me_info.kind.is_computer();
        if parts.is_some() {
            crate::media::loopback::prepare(&cfg.dir);
        }
        let sounds_dir = parts.as_ref().map(|p| p.sounds.clone());
        let (from_media, from_media_rx) = mpsc::unbounded_channel();
        let (to_media, to_media_rx) = mpsc::unbounded_channel();
        let media = parts.map(|mut p| {
            p.backgrounds.push(cfg.dir.join("backgrounds"));
            MediaHost::start(
                p,
                Arc::new(SessionOut {
                    tx: from_media,
                    levels: levels_tx.clone(),
                    preview: preview_tx.clone(),
                }),
            )
        });
        let inner = Arc::new(SessionInner {
            dir: cfg.dir,
            hub,
            announcer: Mutex::new(announcer),
            input,
            setups,
            deck_runner,
            state: Mutex::new(SessionState {
                core,
                roles: RoleManager::new(),
                connected: HashSet::new(),
                reconnectors: HashMap::new(),
            }),
            state_tx,
            event_tx,
            levels_tx,
            preview_tx,
            quit_tx,
            offer_timer: Mutex::new(None),
            bg_tasks: Mutex::new(Vec::new()),
            media,
            to_media,
            features: Features::default(),
        });

        let session = Arc::new(Self {
            inner: Arc::clone(&inner),
        });

        let talk = Talk::new(
            Arc::clone(&inner.hub),
            inner.event_tx.clone(),
            inner.dir.clone(),
        );
        let run: Run = {
            let weak = Arc::downgrade(&session);
            let rt = talk.rt.clone();
            Arc::new(move |cmd| {
                let Some(me) = weak.upgrade() else { return };
                rt.spawn(async move {
                    if let Err(f) = me.run_command(cmd).await {
                        log::debug!("feature: {}", f.message);
                    }
                });
            })
        };
        let press: Press = {
            let input = Arc::clone(&inner.input);
            Arc::new(move |codes| {
                let mut sink = input.lock().unwrap_or_else(|e| e.into_inner());
                for &c in codes {
                    sink.key(c, true);
                }
                for &c in codes.iter().rev() {
                    sink.key(c, false);
                }
            })
        };
        let write: TypeText = {
            let input = Arc::clone(&inner.input);
            Arc::new(move |s, back| {
                let mut sink = input.lock().unwrap_or_else(|e| e.into_inner());
                sink.text(s, back);
            })
        };
        let mut all: Vec<Arc<dyn Feature>> = vec![
            Arc::new(clip::Clip::new(&talk, Arc::clone(&press))),
            Arc::new(home::Photos::new(&talk, dirs::picture_dir())),
            Arc::new(home::Agenda::new(&talk)),
            Arc::new(wall::Wall::new(&talk, Arc::clone(&run))),
            Arc::new(files::Files::new(&talk)),
            Arc::new(sound::Mixer::new(&talk)),
            Arc::new(sound::NowPlaying::new(&talk)),
            Arc::new(pc::Monitor::new(&talk)),
            Arc::new(pc::Power::new(&talk, pc::real_power())),
            Arc::new(pc::Apps(talk.clone())),
            Arc::new(pc::AskSetup(talk.clone())),
            Arc::new(scan::Scans::new(
                &talk,
                scan::folder(&talk),
                Arc::new(crate::apps::system::open),
            )),
            Arc::new(screens::ScreenList::new(&talk, inner.media.as_ref())),
            Arc::new(screens::Rest::new(&talk)),
        ];
        let own = Arc::new(deck::Own {
            state: inner.state_tx.subscribe(),
            run: Arc::clone(&run),
            host: inner.media.as_ref().map(Arc::downgrade).unwrap_or_default(),
            talk: talk.clone(),
        });
        {
            let own = Arc::clone(&own);
            system_host.set_own(Box::new(move |what, id| own.act(what, id)));
        }
        all.push(Arc::new(deck::DeckFeature::new(
            &talk,
            &inner.deck_runner,
            &own,
        )));
        let sounds = inner
            .media
            .as_ref()
            .zip(sounds_dir)
            .map(|(m, dir)| sound::Sounds::new(&talk, dir, m.microphone()));
        // Tests must not take keys of the computer they run on.
        if is_computer && cfg.announce {
            all.push(Arc::new(keys::HotkeysFeature::new(
                &talk,
                &own,
                sounds.as_ref(),
                |fired| crate::hotkeys::system(fired, std::env::current_exe().ok()),
            )));
        }
        if let Some(m) = &inner.media {
            let p = party::Parties::new(&talk, inner.state_tx.subscribe(), m.pads());
            all.push(Arc::new(party::PartyFeature(p)));
            all.push(Arc::new(avatar::Avatars::new(&talk, m)));
        }
        // Tests stay silent.
        if is_computer && cfg.announce {
            all.push(Arc::new(pads::PadsFeature(pads::real(&talk))));
            let world = tv::Home {
                dir: inner.dir.clone(),
                name: format!("yfph on {}", inner.hub.identity().me().name),
            };
            let host = inner.media.as_ref().map(Arc::downgrade).unwrap_or_default();
            let tvs = tv::Tvs::new(&talk, Box::new(world), host);
            if let Some(m) = &inner.media {
                let easy = access::Access::new(
                    &talk,
                    Box::new(access::Computer {
                        host: Arc::downgrade(m),
                    }),
                    Arc::clone(&inner.input),
                    Arc::clone(&press),
                    Arc::clone(&write),
                );
                easy.listen_to(m);
                all.push(Arc::new(access::AccessFeature(easy, talk.clone())));
                let desk = dictate::Computer {
                    host: Arc::downgrade(m),
                    write,
                    press: Arc::clone(&press),
                    run: Arc::clone(&run),
                    tvs: Arc::downgrade(&tvs),
                    program: std::env::current_exe().ok(),
                    over: Default::default(),
                    apps: Default::default(),
                };
                let d = dictate::Dictate::new(&talk, Box::new(desk));
                d.listen_to(m);
                all.push(Arc::new(dictate::DictateFeature(d)));
            }
            all.push(Arc::new(tv::TvFeature(tvs)));
        }
        if is_computer {
            let found = cfg.announce.then(crate::discovery::Finder::start).flatten();
            let real = cfg.announce;
            let edge = edge::Edge::new(
                &talk,
                inner.state_tx.subscribe(),
                Arc::clone(&inner.input),
                Box::new(move |got| {
                    if real {
                        crate::edge::system(got)
                    } else {
                        Err("Not in a test.")
                    }
                }),
                Box::new(edge::desktop),
                found,
            );
            if real {
                edge.keep_near(&inner.hub);
            }
            all.push(Arc::new(edge::EdgeFeature(edge)));
        }
        let autos = is_computer.then(|| {
            auto::Autos::new(
                &talk,
                &inner.deck_runner,
                &own,
                press,
                sounds.as_ref(),
                cfg.announce,
            )
        });
        if let Some(a) = &autos {
            let plugins = Arc::clone(a.plugins());
            system_host.set_plugins(Box::new(move |id, step, args| plugins.step(id, step, args)));
            all.push(Arc::new(auto::PluginsFeature(Arc::clone(a))));
            all.push(Arc::new(keys::Notify));
            all.push(Arc::new(auto::AutoFeature(Arc::clone(a))));
        }
        if let (Some(media), Some(sounds)) = (&inner.media, sounds) {
            let tap = Arc::clone(&sounds);
            system_host.set_sounds(Box::new(move |id| tap.tap(id).map_err(|f| f.message)));
            all.push(Arc::new(sound::SoundsFeature(sounds)));
            all.push(look::Look::new(&talk, media, inner.preview_tx.subscribe()));
            all.push(Arc::new(sound::Speakers::new(&talk, media)));
            all.push(Arc::new(look::Director::new(&talk, media)));
            all.push(Arc::new(wall::ClassShare::new(&talk, media)));
            all.push(Arc::new(slides::Slides::new(
                &talk,
                media,
                std::env::current_exe().ok(),
            )));
            all.push(Arc::new(phone::PhoneView::new(
                &talk,
                media,
                phone::folders(&talk),
            )));
            all.push(Arc::new(guard::Watching(guard::Rooms::new(
                &talk,
                media,
                inner.state_tx.subscribe(),
                phone::folders(&talk),
                media.models(),
            ))));
            all.push(Arc::new(shoot::Shoot::new(
                &talk,
                phone::folders(&talk),
                media.models(),
            )));
            all.push(Arc::new(sound::HearFirst::new(&talk, media.microphone())));
        }
        inner.features.set(all);

        spawn_hub_event_loop(Arc::clone(&inner), hub_rx);
        spawn_role_tick_loop(Arc::clone(&inner));
        spawn_media_loops(&inner, to_media_rx, from_media_rx);
        if is_computer && cfg.announce {
            spawn_front_app_loop(Arc::clone(&inner));
        }

        Ok(session)
    }

    /// Returns a reference to this session's [`DeckRunner`].
    pub fn deck_runner(&self) -> &Arc<DeckRunner> {
        &self.inner.deck_runner
    }

    /// The camera, microphone and sound of this computer.
    pub fn media(&self) -> Option<&Arc<MediaHost>> {
        self.inner.media.as_ref()
    }

    /// Returns a snapshot of the current [`CoreState`].
    pub fn state(&self) -> CoreState {
        self.inner.state_tx.borrow().clone()
    }

    /// Subscribes to [`CoreState`] updates (latest value is always immediately available).
    pub fn subscribe_state(&self) -> watch::Receiver<CoreState> {
        self.inner.state_tx.subscribe()
    }

    /// Subscribes to one-shot [`CoreEvent`] notifications.
    pub fn subscribe_events(&self) -> broadcast::Receiver<CoreEvent> {
        self.inner.event_tx.subscribe()
    }

    /// Subscribes to audio level meter pushes.
    pub fn subscribe_levels(&self) -> broadcast::Receiver<LevelsPush> {
        self.inner.levels_tx.subscribe()
    }

    /// Subscribes to live RGBA preview frames.
    pub fn subscribe_preview(&self) -> broadcast::Receiver<PreviewFrame> {
        self.inner.preview_tx.subscribe()
    }

    /// Subscribes to explicit quit notifications triggered by [`Command::Quit`].
    pub fn subscribe_quit(&self) -> watch::Receiver<bool> {
        self.inner.quit_tx.subscribe()
    }

    /// Returns the underlying [`Hub`].
    pub fn hub(&self) -> &Arc<Hub> {
        &self.inner.hub
    }

    /// Returns the TCP port the peer link listener is bound to.
    pub fn local_port(&self) -> u16 {
        self.inner.hub.local_port()
    }

    /// Broadcasts an audio level meter sample to watching IPC clients.
    pub fn publish_levels(&self, role: RoleId, v: Vec<f64>) {
        let _ = self.inner.levels_tx.send(LevelsPush { role, v });
    }

    /// Broadcasts a preview frame to watching IPC clients.
    pub fn publish_preview(&self, frame: PreviewFrame) {
        let _ = self.inner.preview_tx.send(frame);
    }

    /// Forwards a low-latency input message (`in.*`) to the active connected peer without waiting.
    pub fn send_input(&self, msg: Message) {
        if !is_input_message(&msg) {
            return;
        }
        let target = {
            let guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            active_connected_peer(&guard)
        };
        if let Some(peer_id) = target {
            self.inner.hub.send(&peer_id, msg);
        }
    }

    /// Forwards an RTC signaling message (`rtc.*`) to `device_id` without waiting.
    pub fn send_rtc(&self, device_id: &DeviceId, msg: Message) {
        if matches!(
            msg,
            Message::RtcOffer { .. }
                | Message::RtcAnswer { .. }
                | Message::RtcIce { .. }
                | Message::RtcClose { .. }
        ) {
            self.inner.hub.send(device_id, msg);
        }
    }

    /// Executes a UI [`Command`] and broadcasts any resulting state changes.
    pub async fn run_command(&self, cmd: Command) -> Result<(), AppFailure> {
        match cmd {
            Command::ShowPairing => {
                let offer = self.inner.hub.make_offer();
                activate_offer(&self.inner, offer);
                start_offer_refresh_timer(Arc::clone(&self.inner));
                Ok(())
            }
            Command::HidePairing => {
                cancel_offer_refresh_timer(&self.inner);
                self.inner.hub.drop_offer();
                clear_offer(&self.inner);
                Ok(())
            }
            Command::PairWithLink { link } => {
                let peer_id = self
                    .inner
                    .hub
                    .pair_link(&link)
                    .await
                    .map_err(AppFailure::from)?;
                on_local_paired(&self.inner, &peer_id);
                Ok(())
            }
            Command::PairWithCode { device, code } => {
                let peer_id = self
                    .inner
                    .hub
                    .pair_code(&device, &code)
                    .await
                    .map_err(AppFailure::from)?;
                on_local_paired(&self.inner, &peer_id);
                Ok(())
            }
            // Phones look for computers, not the other way round.
            Command::Seen { .. } => Ok(()),
            Command::UseDevice { id } => {
                if self.inner.hub.trust_store().get(&id).is_none() {
                    return Err(AppFailure::of(FailureCode::NotFound));
                }
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.use_device(&id);
                    sync_devices_and_roles(&self.inner, &mut guard);
                    broadcast_core(&self.inner, &guard.core);
                    actions
                };
                dispatch_actions(&self.inner.hub, actions);
                Ok(())
            }
            Command::RenameDevice { id, name } => {
                let trimmed = name.trim().to_owned();
                if trimmed.is_empty() {
                    return Err(AppFailure::of(FailureCode::Unknown));
                }
                if !self.inner.hub.trust_store().rename(&id, trimmed) {
                    return Err(AppFailure::of(FailureCode::NotFound));
                }
                let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                sync_devices_and_roles(&self.inner, &mut guard);
                broadcast_core(&self.inner, &guard.core);
                Ok(())
            }
            Command::ForgetDevice { id } => {
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(reconn) = guard.reconnectors.remove(&id) {
                        reconn.stop();
                    }
                    guard.connected.remove(&id);
                    let mut actions = Vec::new();
                    let active_roles: Vec<RoleId> = guard
                        .roles
                        .snapshot()
                        .get(&id)
                        .map(|m| m.keys().copied().collect())
                        .unwrap_or_default();
                    for role in active_roles {
                        actions.extend(guard.roles.stop(&id, role));
                    }
                    actions
                };
                // Send forget (which transmits Bye(Forgotten) and drops trust) before broadcasting.
                let _ = actions;
                self.inner.hub.forget(&id);
                let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                sync_devices_and_roles(&self.inner, &mut guard);
                broadcast_core(&self.inner, &guard.core);
                Ok(())
            }
            Command::RingDevice { id } => {
                let is_connected = {
                    let guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.connected.contains(&id)
                };
                if !is_connected {
                    return Err(AppFailure::of(FailureCode::LinkLost));
                }
                self.inner.hub.send(&id, Message::Ring);
                Ok(())
            }
            Command::StartRole {
                phone_id,
                role,
                settings,
            } => {
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    if !guard.connected.contains(&phone_id) {
                        // Nobody would hear it, and it would look like starting for ever.
                        return Err(AppFailure::of(FailureCode::LinkLost));
                    }
                    let actions = guard.roles.start(&phone_id, role, settings, Instant::now());
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&self.inner, &guard.core);
                    actions
                };
                dispatch_actions(&self.inner.hub, actions);
                Ok(())
            }
            Command::ChangeRole {
                phone_id,
                role,
                settings,
            } => {
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.change(&phone_id, role, settings);
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&self.inner, &guard.core);
                    actions
                };
                dispatch_actions(&self.inner.hub, actions);
                Ok(())
            }
            Command::StopRole { phone_id, role } => {
                if is_input_role(role) {
                    release_input(&self.inner);
                }
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.stop(&phone_id, role);
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&self.inner, &guard.core);
                    actions
                };
                dispatch_actions(&self.inner.hub, actions);
                Ok(())
            }
            Command::StopAll => {
                release_input(&self.inner);
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.stop_all();
                    guard.core.running_preset = None;
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&self.inner, &guard.core);
                    actions
                };
                dispatch_actions(&self.inner.hub, actions);
                Ok(())
            }
            Command::SaveDeck { deck } => {
                let is_computer = {
                    let guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.core.me.kind.is_computer()
                };
                let saved = if is_computer {
                    match self.inner.deck_runner.apply_put(deck, false) {
                        Ok(d) => d,
                        Err(current) => {
                            let mut guard =
                                self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                            guard.core.deck = current;
                            broadcast_core(&self.inner, &guard.core);
                            return Err(AppFailure::of(FailureCode::Refused));
                        }
                    }
                } else {
                    deck
                };
                write_json_atomic(&self.inner.dir, DECK_FILE, &saved).map_err(AppFailure::from)?;
                let peers = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.core.deck = saved.clone();
                    broadcast_core(&self.inner, &guard.core);
                    guard.connected.iter().cloned().collect::<Vec<_>>()
                };
                for peer in peers {
                    let msg = if is_computer {
                        Message::DeckState {
                            deck: saved.clone(),
                        }
                    } else {
                        Message::DeckPut {
                            deck: saved.clone(),
                        }
                    };
                    self.inner.hub.send(&peer, msg);
                }
                Ok(())
            }
            Command::RunButton { id, long } => {
                let (is_phone, peers) = {
                    let guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.core.me.kind.is_phone() {
                        (
                            true,
                            active_connected_peer(&guard)
                                .into_iter()
                                .collect::<Vec<_>>(),
                        )
                    } else {
                        (false, Vec::new())
                    }
                };
                if is_phone {
                    for peer in peers {
                        self.inner.hub.send(
                            &peer,
                            Message::DeckRun {
                                id: id.clone(),
                                long,
                            },
                        );
                    }
                    Ok(())
                } else {
                    match self.inner.deck_runner.run(&id, long).await {
                        DeckRunOutcome::Completed | DeckRunOutcome::Cancelled => Ok(()),
                        DeckRunOutcome::NotFound => Err(AppFailure::of(FailureCode::NotFound)),
                        DeckRunOutcome::Failed(f) => Err(AppFailure::new(
                            FailureCode::Refused,
                            format!(
                                "Step {} ({}) failed: {}",
                                f.step_index + 1,
                                f.kind,
                                f.reason
                            ),
                            None,
                        )),
                    }
                }
            }
            Command::SavePresets { list } => {
                write_json_atomic(&self.inner.dir, PRESETS_FILE, &list)
                    .map_err(AppFailure::from)?;
                let peers = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.core.presets = list.clone();
                    broadcast_core(&self.inner, &guard.core);
                    guard.connected.iter().cloned().collect::<Vec<_>>()
                };
                for peer in peers {
                    self.inner.hub.send(
                        &peer,
                        Message::PresetsState {
                            presets: list.clone(),
                        },
                    );
                }
                Ok(())
            }
            Command::StartPreset { id } => {
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(preset) = guard.core.presets.iter().find(|p| p.id == id).cloned()
                    else {
                        return Err(AppFailure::of(FailureCode::NotFound));
                    };
                    let target = active_connected_peer(&guard);
                    let mut actions = Vec::new();
                    if let Some(peer_id) = target {
                        let now = Instant::now();
                        actions = guard
                            .roles
                            .start_preset(&peer_id, &preset.roles, false, now);
                    }
                    guard.core.running_preset = Some(id);
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&self.inner, &guard.core);
                    actions
                };
                dispatch_actions(&self.inner.hub, actions);
                Ok(())
            }
            Command::StopPreset => {
                release_input(&self.inner);
                let actions = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let actions = guard.roles.stop_preset();
                    guard.core.running_preset = None;
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&self.inner, &guard.core);
                    actions
                };
                dispatch_actions(&self.inner.hub, actions);
                Ok(())
            }
            Command::RunSetup { id } => {
                let done = self.do_setup(id.clone(), |s| s.run()).await;
                if done.is_ok() {
                    self.watch_setup(id);
                }
                done
            }
            Command::UndoSetup { id } => self.do_setup(id, |s| s.undo()).await,
            Command::TestSetup { id } => self.do_setup(id, |s| s.test()).await,
            Command::SetVolume { v } => {
                let clamped = v.clamp(0.0, 1.0);
                let runner = Arc::clone(&self.inner.deck_runner);
                tokio::task::spawn_blocking(move || {
                    if let Err(e) = runner.host().set_volume(clamped) {
                        log::warn!("volume: {e}");
                    }
                });
                let (info, peers) = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    let info = guard
                        .core
                        .computer
                        .get_or_insert_with(ComputerInfo::default);
                    info.volume = clamped;
                    info.muted = clamped <= 0.0;
                    let info_clone = info.clone();
                    broadcast_core(&self.inner, &guard.core);
                    (
                        info_clone,
                        guard.connected.iter().cloned().collect::<Vec<_>>(),
                    )
                };
                for peer in peers {
                    self.inner
                        .hub
                        .send(&peer, Message::Computer { info: info.clone() });
                }
                Ok(())
            }
            Command::SaveSettings { map } => {
                let merged = {
                    let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
                    for (k, v) in map {
                        guard.core.settings.insert(k, v);
                    }
                    self.inner.state_tx.send_replace(guard.core.clone());
                    guard.core.settings.clone()
                };
                follow_settings(&merged);
                write_json_atomic(&self.inner.dir, SETTINGS_FILE, &merged)
                    .map_err(AppFailure::from)?;
                Ok(())
            }
            Command::Tell { to, topic, v } => {
                if !to.is_empty() {
                    self.inner.hub.send(&to, Message::Tell { topic, v });
                    return Ok(());
                }
                if self.inner.features.on_tell(&to, &topic, v) {
                    Ok(())
                } else {
                    Err(AppFailure::of(FailureCode::NotSupported))
                }
            }
            Command::Quit => {
                self.shutdown_gracefully();
                Ok(())
            }
            Command::Unknown { tag, .. } => {
                log::debug!("ignoring unknown command tag: {tag}");
                Ok(())
            }
        }
    }

    /// Setups ask for passwords and download things, so they get a thread.
    async fn do_setup(
        &self,
        id: String,
        work: fn(&dyn Setup) -> Result<(), AppFailure>,
    ) -> Result<(), AppFailure> {
        let inner = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let setup = inner
                .setups
                .iter()
                .find(|s| s.id() == id)
                .ok_or_else(|| AppFailure::of(FailureCode::NotFound))?;
            let res = work(setup.as_ref());
            refresh_setup_items(&inner);
            res
        })
        .await
        .unwrap_or_else(|_| Err(AppFailure::of(FailureCode::Refused)))
    }

    /// Some setups go on in the settings of the system, so the list looks again until it is done.
    fn watch_setup(&self, id: String) {
        let inner = Arc::downgrade(&self.inner);
        tokio::task::spawn_blocking(move || {
            for _ in 0..60 {
                let Some(inner) = inner.upgrade() else { return };
                let ready = |s: &SetupItem| s.id == id && s.state == SetupState::Ok;
                refresh_setup_items(&inner);
                let guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                if guard.core.setup.iter().any(ready) || *inner.quit_tx.borrow() {
                    return;
                }
                drop(guard);
                drop(inner);
                std::thread::sleep(Duration::from_secs(2));
            }
        });
    }

    /// Gracefully stops roles, releases any held input, notifies connected peers with `Bye(Closing)`,
    /// drops pairing offers, stops background loops, and signals the quit watch channel.
    pub fn shutdown_gracefully(&self) {
        release_input(&self.inner);
        cancel_offer_refresh_timer(&self.inner);
        self.inner.hub.drop_offer();
        clear_offer(&self.inner);

        let (actions, peers) = {
            let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            for (_, reconn) in guard.reconnectors.drain() {
                reconn.stop();
            }
            let actions = guard.roles.stop_all();
            guard.core.running_preset = None;
            guard.core.roles = guard.roles.snapshot();
            let peers: Vec<DeviceId> = guard.connected.iter().cloned().collect();
            broadcast_core(&self.inner, &guard.core);
            (actions, peers)
        };
        dispatch_actions(&self.inner.hub, actions);
        for peer in peers {
            self.inner.hub.send(
                &peer,
                Message::Bye {
                    why: ByeReason::Closing,
                },
            );
        }

        self.inner.quit_tx.send_replace(true);
        stop_bg_tasks(&self.inner);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        cancel_offer_refresh_timer(&self.inner);
        stop_bg_tasks(&self.inner);
        let mut guard = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        for (_, reconn) in guard.reconnectors.drain() {
            reconn.stop();
        }
        let mut ann = self
            .inner
            .announcer
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        *ann = None;
    }
}

fn spawn_hub_event_loop(inner: Arc<SessionInner>, mut rx: mpsc::Receiver<HubEvent>) {
    let task_inner = Arc::clone(&inner);
    let handle = tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            handle_hub_event(&task_inner, ev);
        }
    });
    inner
        .bg_tasks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(handle);
}

fn spawn_role_tick_loop(inner: Arc<SessionInner>) {
    let task_inner = Arc::clone(&inner);
    let handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(ROLE_TICK_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let actions = {
                let mut guard = task_inner.state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.tick(Instant::now());
                if !actions.is_empty() {
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&task_inner, &guard.core);
                }
                actions
            };
            dispatch_actions(&task_inner.hub, actions);
        }
    });
    inner
        .bg_tasks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(handle);
}

fn handle_hub_event(inner: &Arc<SessionInner>, event: HubEvent) {
    match event {
        HubEvent::OfferUsed(_dev_id) => {
            cancel_offer_refresh_timer(inner);
            clear_offer(inner);
        }
        HubEvent::Linked(dev_id) => {
            let (actions, deck, computer, presets) = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.connected.insert(dev_id.clone());
                let mut actions = Vec::new();
                if guard.roles.active_device().is_none() && !peer_is_computer(inner, &dev_id) {
                    actions.extend(guard.roles.use_device(&dev_id));
                }
                sync_devices_and_roles(inner, &mut guard);
                broadcast_core(inner, &guard.core);
                (
                    actions,
                    guard
                        .core
                        .me
                        .kind
                        .is_computer()
                        .then(|| guard.core.deck.clone()),
                    guard.core.computer.clone(),
                    guard.core.presets.clone(),
                )
            };
            dispatch_actions(&inner.hub, actions);
            let (weak, id) = (Arc::downgrade(inner), dev_id.clone());
            tokio::spawn(async move {
                // The phone takes its roles up again by itself. What it left is off.
                tokio::time::sleep(Duration::from_secs(6)).await;
                let Some(inner) = weak.upgrade() else { return };
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                if guard.connected.contains(&id) && guard.roles.drop_paused(&id) {
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(&inner, &guard.core);
                }
            });
            if let Some(deck) = deck {
                inner.hub.send(&dev_id, Message::DeckState { deck });
                inner.hub.send(&dev_id, Message::PresetsState { presets });
            }
            if let Some(info) = computer {
                inner.hub.send(&dev_id, Message::Computer { info });
            }
        }
        HubEvent::Lost(dev_id) => {
            release_input(inner);
            let _ = inner.to_media.send(ToMedia::Lost(dev_id.clone()));
            inner.features.on_gone(&dev_id);
            let actions = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.connected.remove(&dev_id);
                let actions = guard.roles.on_link_lost(&dev_id);
                sync_devices_and_roles(inner, &mut guard);
                broadcast_core(inner, &guard.core);

                // Kick or start a per-device Reconnector if this peer is still trusted and reachable.
                // Computers find each other again in another way.
                let phone = !peer_is_computer(inner, &dev_id);
                if let Some(trusted) = inner.hub.trust_store().get(&dev_id).filter(|_| phone) {
                    if !trusted.last_addresses.is_empty() {
                        if let Some(reconn) = guard.reconnectors.get(&dev_id) {
                            reconn.kick();
                        } else {
                            let hub = Arc::clone(&inner.hub);
                            let id = dev_id.clone();
                            let reconn = Reconnector::start(move || {
                                let hub = Arc::clone(&hub);
                                let id = id.clone();
                                async move { hub.connect(&id).await.is_ok() }
                            });
                            guard.reconnectors.insert(dev_id.clone(), reconn);
                        }
                    }
                }
                actions
            };
            dispatch_actions(&inner.hub, actions);
        }
        HubEvent::Message(dev_id, msg) => handle_peer_message(inner, dev_id, msg),
    }
}

fn handle_peer_message(inner: &Arc<SessionInner>, dev_id: DeviceId, msg: Message) {
    match msg {
        Message::RoleStart { role, settings } => {
            let actions = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard
                    .roles
                    .on_remote_start(&dev_id, role, settings, Instant::now());
                guard.core.roles = guard.roles.snapshot();
                broadcast_core(inner, &guard.core);
                actions
            };
            dispatch_actions(&inner.hub, actions);
        }
        Message::RoleChange { role, settings } => {
            let actions = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.on_remote_change(&dev_id, role, settings);
                guard.core.roles = guard.roles.snapshot();
                broadcast_core(inner, &guard.core);
                actions
            };
            dispatch_actions(&inner.hub, actions);
        }
        Message::RoleStop { role } => {
            if is_input_role(role) {
                release_input(inner);
            }
            let actions = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.on_remote_stop(&dev_id, role);
                guard.core.roles = guard.roles.snapshot();
                broadcast_core(inner, &guard.core);
                actions
            };
            dispatch_actions(&inner.hub, actions);
        }
        Message::RoleState {
            role,
            run,
            settings,
            used_by,
            problem,
        } => {
            if is_input_role(role) && run != RoleRun::On {
                release_input(inner);
            }
            let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.roles.on_remote_state(
                &dev_id,
                role,
                RoleStatus {
                    run,
                    settings,
                    used_by,
                    problem,
                },
                Instant::now(),
            );
            guard.core.roles = guard.roles.snapshot();
            broadcast_core(inner, &guard.core);
        }
        msg @ (Message::RtcOffer { .. }
        | Message::RtcAnswer { .. }
        | Message::RtcIce { .. }
        | Message::RtcClose { .. }) => {
            if inner.media.is_some() {
                let _ = inner.to_media.send(ToMedia::Rtc(dev_id, msg));
                return;
            }
            let _ = inner.event_tx.send(CoreEvent::RtcSignal {
                device_id: dev_id,
                msg,
            });
        }
        Message::Ring => {
            let _ = inner.event_tx.send(CoreEvent::RingRequest { from: dev_id });
        }
        Message::Tell { topic, v } => {
            if !inner.features.on_tell(&dev_id, &topic, v.clone()) {
                let _ = inner.event_tx.send(CoreEvent::Told {
                    from: dev_id,
                    topic,
                    v,
                });
            }
        }
        Message::Toast { code } => {
            let _ = inner.event_tx.send(CoreEvent::Toast {
                code,
                message: None,
            });
        }
        Message::Phone {
            battery,
            charging,
            hot,
            cable,
        } => {
            let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(dev) = guard.core.devices.iter_mut().find(|d| d.id == dev_id) {
                dev.battery = battery;
                dev.charging = charging;
                dev.hot = hot;
                dev.via = Some(if cable { "USB" } else { "Wi-Fi" }.to_owned());
                broadcast_core(inner, &guard.core);
            }
        }
        // It tells about itself, and this computer knows itself best.
        Message::Computer { .. } if is_computer(inner) => {}
        Message::Computer { info } => {
            let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.core.computer = Some(info);
            broadcast_core(inner, &guard.core);
        }
        // A computer keeps its own deck. A phone may ask for changes, but not replace it.
        Message::DeckState { .. } if is_computer(inner) => {}
        Message::DeckState { deck } => {
            if let Err(err) = write_json_atomic(&inner.dir, DECK_FILE, &deck) {
                log::warn!("failed to persist deck.json: {err}");
            }
            let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.core.deck = deck;
            broadcast_core(inner, &guard.core);
        }
        Message::DeckPut { deck } => {
            // Computer owns the deck: reject stale `rev` and strip phone-supplied `scriptAllowed`.
            match inner.deck_runner.apply_put(deck, true) {
                Ok(saved) => {
                    if let Err(err) = write_json_atomic(&inner.dir, DECK_FILE, &saved) {
                        log::warn!("failed to persist deck.json: {err}");
                    }
                    let peers = {
                        let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                        guard.core.deck = saved.clone();
                        broadcast_core(inner, &guard.core);
                        guard.connected.iter().cloned().collect::<Vec<_>>()
                    };
                    for peer in peers {
                        inner.hub.send(
                            &peer,
                            Message::DeckState {
                                deck: saved.clone(),
                            },
                        );
                    }
                }
                Err(authoritative) => {
                    inner.hub.send(
                        &dev_id,
                        Message::DeckState {
                            deck: authoritative,
                        },
                    );
                }
            }
        }
        Message::DeckRun { id, long } => {
            let runner = Arc::clone(&inner.deck_runner);
            let hub = Arc::clone(&inner.hub);
            let event_tx = inner.event_tx.clone();
            let peer = dev_id.clone();
            tokio::spawn(async move {
                if let DeckRunOutcome::Failed(f) = runner.run(&id, long).await {
                    let msg = format!(
                        "Step {} ({}) failed: {}",
                        f.step_index + 1,
                        f.kind,
                        f.reason
                    );
                    let _ = event_tx.send(CoreEvent::Toast {
                        code: "refused".to_owned(),
                        message: Some(msg),
                    });
                    hub.send(
                        &peer,
                        Message::Toast {
                            code: "refused".to_owned(),
                        },
                    );
                }
            });
        }
        Message::PresetsState { .. } if is_computer(inner) => {}
        Message::PresetsState { presets } | Message::PresetsPut { presets } => {
            if let Err(err) = write_json_atomic(&inner.dir, PRESETS_FILE, &presets) {
                log::warn!("failed to persist presets.json: {err}");
            }
            let peers = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.core.presets = presets.clone();
                broadcast_core(inner, &guard.core);
                guard.connected.iter().cloned().collect::<Vec<_>>()
            };
            // Every phone has the same ones.
            for peer in peers {
                let presets = presets.clone();
                inner.hub.send(&peer, Message::PresetsState { presets });
            }
        }
        Message::PresetStart { id } => {
            let actions = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                let mut actions = Vec::new();
                if let Some(preset) = guard.core.presets.iter().find(|p| p.id == id).cloned() {
                    let now = Instant::now();
                    for pr in preset.roles {
                        actions.extend(guard.roles.start(&dev_id, pr.role, pr.settings, now));
                    }
                    guard.core.running_preset = Some(id);
                    guard.core.roles = guard.roles.snapshot();
                    broadcast_core(inner, &guard.core);
                }
                actions
            };
            dispatch_actions(&inner.hub, actions);
        }
        Message::PresetStop => {
            release_input(inner);
            let actions = {
                let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
                let actions = guard.roles.stop_all();
                guard.core.running_preset = None;
                guard.core.roles = guard.roles.snapshot();
                broadcast_core(inner, &guard.core);
                actions
            };
            dispatch_actions(&inner.hub, actions);
        }
        Message::Levels { role, v } => {
            let _ = inner.levels_tx.send(LevelsPush { role, v });
        }
        Message::Bye { why } => {
            release_input(inner);
            let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
            match why {
                ByeReason::Forgotten => {
                    if let Some(reconn) = guard.reconnectors.remove(&dev_id) {
                        reconn.stop();
                    }
                    inner.hub.trust_store().remove(&dev_id);
                    guard.connected.remove(&dev_id);
                    let _ = guard.roles.forget(&dev_id);
                }
                // The phone chose to leave, so nothing waits for it.
                ByeReason::Switched | ByeReason::Closing => {
                    guard.connected.remove(&dev_id);
                    let _ = guard.roles.forget(&dev_id);
                }
            }
            sync_devices_and_roles(inner, &mut guard);
            broadcast_core(inner, &guard.core);
        }
        Message::InMove { dx, dy } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.move_by(dx as f32, dy as f32);
            }
        }
        Message::InPoint { x, y, on } => {
            if peer_has_input_role(inner, &dev_id) {
                if let Some(p) = place_of(inner, &dev_id, &on) {
                    let (x, y) = p.at(x, y);
                    let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                    sink.move_to(x, y);
                }
            }
        }
        Message::InPen {
            x,
            y,
            p,
            tx,
            ty,
            e,
            d,
            n,
            on,
        } => {
            if peer_has_input_role(inner, &dev_id) {
                if let Some(at) = place_of(inner, &dev_id, &on) {
                    let (x, y) = at.at(x, y);
                    let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                    sink.pen(Pen {
                        x,
                        y,
                        pressure: p.clamp(0.0, 1.0),
                        tilt_x: tx.clamp(-90.0, 90.0),
                        tilt_y: ty.clamp(-90.0, 90.0),
                        eraser: e,
                        down: d,
                        near: n,
                    });
                }
            }
        }
        Message::InScroll { dx, dy } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.scroll(dx as f32, dy as f32);
            }
        }
        Message::InZoom { d } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.zoom(d as f32);
            }
        }
        Message::InButton { b, down } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.button(b, down);
            }
        }
        Message::InKey { code, down } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.key(code, down);
            }
        }
        Message::InCombo { codes } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                for &c in &codes {
                    sink.key(c, true);
                }
                for &c in codes.iter().rev() {
                    sink.key(c, false);
                }
            }
        }
        Message::InText { s, back } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.text(&s, back);
            }
        }
        Message::InMedia { k } => {
            if peer_has_input_role(inner, &dev_id) {
                let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.media(k);
            }
        }
        Message::Hello { .. }
        | Message::Ping { .. }
        | Message::Pong { .. }
        | Message::Sound { .. }
        | Message::Unknown { .. } => {}
    }
}

fn activate_offer(inner: &Arc<SessionInner>, offer: Offer) {
    {
        let ann = inner.announcer.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(a) = ann.as_ref() {
            if let Err(err) = a.set_session(Some(&offer.session)) {
                log::warn!("failed to set mDNS pairing session: {err}");
            }
        }
    }
    let pair_offer = PairOffer {
        link: offer.link(),
        code: offer.code().to_owned(),
        expires: unix_secs_to_iso8601(offer.expires),
    };
    let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    guard.core.offer = Some(pair_offer);
    broadcast_core(inner, &guard.core);
}

fn clear_offer(inner: &Arc<SessionInner>) {
    {
        let ann = inner.announcer.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(a) = ann.as_ref() {
            let _ = a.set_session(None);
        }
    }
    let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    if guard.core.offer.take().is_some() {
        broadcast_core(inner, &guard.core);
    }
}

fn start_offer_refresh_timer(inner: Arc<SessionInner>) {
    cancel_offer_refresh_timer(&inner);
    let inner_task = Arc::clone(&inner);
    let handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(OFFER_TTL_SECS));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        // Skip immediate first tick.
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let still_open = {
                let guard = inner_task.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.core.offer.is_some()
            };
            if !still_open {
                break;
            }
            let offer = inner_task.hub.make_offer();
            activate_offer(&inner_task, offer);
        }
    });
    let mut slot = inner.offer_timer.lock().unwrap_or_else(|e| e.into_inner());
    *slot = Some(handle);
}

fn cancel_offer_refresh_timer(inner: &SessionInner) {
    let mut slot = inner.offer_timer.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(handle) = slot.take() {
        handle.abort();
    }
}

fn stop_bg_tasks(inner: &SessionInner) {
    let mut tasks = inner.bg_tasks.lock().unwrap_or_else(|e| e.into_inner());
    for handle in tasks.drain(..) {
        handle.abort();
    }
}

fn on_local_paired(inner: &Arc<SessionInner>, peer_id: &DeviceId) {
    let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    guard.connected.insert(peer_id.clone());
    if guard.roles.active_device().is_none() && !peer_is_computer(inner, peer_id) {
        let _ = guard.roles.use_device(peer_id);
    }
    sync_devices_and_roles(inner, &mut guard);
    broadcast_core(inner, &guard.core);
}

fn dispatch_actions(hub: &Hub, actions: Vec<RoleAction>) {
    for action in actions {
        if let RoleAction::Send { to, msg } = action {
            hub.send(&to, msg);
        }
    }
}

fn sync_devices_and_roles(inner: &SessionInner, st: &mut SessionState) {
    let active_id = st.roles.active_device();
    st.core.devices = devices_from_trust(&inner.hub, &st.connected, active_id, &st.core.devices);
    st.core.roles = st.roles.snapshot();
}

fn devices_from_trust(
    hub: &Hub,
    connected: &HashSet<DeviceId>,
    active_id: Option<&DeviceId>,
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
                active: active_id.is_some_and(|a| a == &t.id),
                battery: prev.and_then(|p| p.battery),
                charging: prev.is_some_and(|p| p.charging),
                hot: prev.is_some_and(|p| p.hot),
                ping_ms: prev.and_then(|p| p.ping_ms),
                via: if is_conn {
                    prev.and_then(|p| p.via.clone())
                        .or_else(|| Some("Wi-Fi".to_owned()))
                } else {
                    None
                },
                can: hub.can_of(&t.id),
                last_seen: t.last_seen,
            }
        })
        .collect()
}

fn active_connected_peer(st: &SessionState) -> Option<DeviceId> {
    if let Some(active) = st.roles.active_device() {
        if st.connected.contains(active) {
            return Some(active.clone());
        }
    }
    // Another computer is no phone.
    st.core
        .devices
        .iter()
        .find(|d| {
            st.connected.contains(&d.id) && !(st.core.me.kind.is_computer() && d.kind.is_computer())
        })
        .map(|d| d.id.clone())
}

fn spawn_media_loops(
    inner: &Arc<SessionInner>,
    mut to: mpsc::UnboundedReceiver<ToMedia>,
    mut from: mpsc::UnboundedReceiver<FromMedia>,
) {
    let Some(media) = inner.media.clone() else {
        return;
    };
    let going = tokio::spawn(async move {
        while let Some(m) = to.recv().await {
            match m {
                ToMedia::Roles(r) => media.sync(&r),
                ToMedia::Rtc(id, m) => media.on_rtc(&id, m),
                ToMedia::Lost(id) => media.on_lost(&id),
            }
        }
    });
    let weak = Arc::downgrade(inner);
    let coming = tokio::spawn(async move {
        while let Some(m) = from.recv().await {
            let Some(inner) = weak.upgrade() else { return };
            match m {
                FromMedia::Send(id, m) => inner.hub.send(&id, m),
                FromMedia::Notice(text) => {
                    let _ = inner.event_tx.send(CoreEvent::Toast {
                        code: "notice".to_owned(),
                        message: Some(text),
                    });
                }
                FromMedia::Note(id, role, by, problem) => {
                    let actions = change_roles(&inner, |r| r.note(&id, role, by, problem));
                    dispatch_actions(&inner.hub, actions);
                }
                FromMedia::Change(id, role, settings) => {
                    let actions = change_roles(&inner, |r| r.change(&id, role, settings));
                    dispatch_actions(&inner.hub, actions);
                }
            }
        }
    });
    inner
        .bg_tasks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .extend([going, coming]);
}

fn change_roles(
    inner: &SessionInner,
    f: impl FnOnce(&mut RoleManager) -> Vec<RoleAction>,
) -> Vec<RoleAction> {
    let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    let actions = f(&mut guard.roles);
    let now = guard.roles.snapshot();
    if guard.core.roles != now {
        guard.core.roles = now;
        broadcast_core(inner, &guard.core);
    }
    actions
}

fn broadcast_core(inner: &SessionInner, core: &CoreState) {
    let _ = inner.to_media.send(ToMedia::Roles(core.roles.clone()));
    inner.state_tx.send_replace(core.clone());
}

fn is_input_message(msg: &Message) -> bool {
    matches!(
        msg,
        Message::InMove { .. }
            | Message::InPoint { .. }
            | Message::InPen { .. }
            | Message::InScroll { .. }
            | Message::InZoom { .. }
            | Message::InButton { .. }
            | Message::InKey { .. }
            | Message::InCombo { .. }
            | Message::InText { .. }
            | Message::InMedia { .. }
    )
}

/// Where a point of a phone's picture is on this computer.
fn place_of(inner: &SessionInner, id: &DeviceId, on: &str) -> Option<Place> {
    inner.media.as_ref()?.place(id, on)
}

fn release_input(inner: &SessionInner) {
    let mut sink = inner.input.lock().unwrap_or_else(|e| e.into_inner());
    sink.release_all();
}

fn refresh_setup_items(inner: &SessionInner) {
    let items: Vec<SetupItem> = inner.setups.iter().map(|s| s.to_item()).collect();
    let mut guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    if guard.core.setup == items {
        return;
    }
    guard.core.setup = items;
    broadcast_core(inner, &guard.core);
}

fn peer_has_input_role(inner: &SessionInner, dev_id: &DeviceId) -> bool {
    let guard = inner.state.lock().unwrap_or_else(|e| e.into_inner());
    guard.core.roles.get(dev_id).is_some_and(|roles| {
        roles
            .iter()
            .any(|(&role, status)| is_input_role(role) && status.run == RoleRun::On)
    })
}

fn spawn_front_app_loop(inner: Arc<SessionInner>) {
    let task_inner = Arc::clone(&inner);
    let handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(FRONT_APP_POLL_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            let front = tokio::task::spawn_blocking(current_front_app)
                .await
                .ok()
                .flatten();
            let next_id = front.as_ref().map(|f| f.id.clone());
            let next_name = front.as_ref().map(|f| f.name.clone());
            let update = {
                let mut guard = task_inner.state.lock().unwrap_or_else(|e| e.into_inner());
                let info = guard
                    .core
                    .computer
                    .get_or_insert_with(ComputerInfo::default);
                if info.front_app != next_id || info.front_app_name != next_name {
                    info.front_app = next_id;
                    info.front_app_name = next_name;
                    let info_clone = info.clone();
                    broadcast_core(&task_inner, &guard.core);
                    Some((
                        info_clone,
                        guard.connected.iter().cloned().collect::<Vec<_>>(),
                    ))
                } else {
                    None
                }
            };
            if let Some((info, peers)) = update {
                for peer in peers {
                    task_inner
                        .hub
                        .send(&peer, Message::Computer { info: info.clone() });
                }
            }
        }
    });
    inner
        .bg_tasks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(handle);
}

fn follow_settings(all: &JsonMap) {
    let keys = all.get("gamepad_keys").and_then(serde_json::Value::as_bool);
    crate::gamepad::AS_KEYS.store(keys.unwrap_or(false), std::sync::atomic::Ordering::Relaxed);
}

/// Two computers: they share a keyboard, but neither is a phone of the other.
fn peer_is_computer(inner: &SessionInner, id: &DeviceId) -> bool {
    is_computer(inner)
        && inner
            .hub
            .trust_store()
            .get(id)
            .is_some_and(|t| t.kind.is_computer())
}

fn is_computer(inner: &SessionInner) -> bool {
    inner.hub.identity().me().kind.is_computer()
}

/// Loads a JSON file from `dir`, moving corrupt files to `<name>.broken` and returning `Default`.
pub fn load_json_or_default<T: DeserializeOwned + Default>(dir: &Path, filename: &str) -> T {
    let path = dir.join(filename);
    if !path.exists() {
        return T::default();
    }
    match fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<T>(&raw).ok())
    {
        Some(val) => val,
        None => {
            let broken = dir.join(format!("{filename}.broken"));
            log::warn!("corrupt {filename}; moving to {filename}.broken");
            let _ = fs::rename(&path, &broken);
            T::default()
        }
    }
}

/// Atomically writes JSON to `dir/filename` via a temporary file + `sync_all` + `rename`.
pub fn write_json_atomic<T: Serialize>(
    dir: &Path,
    filename: &str,
    value: &T,
) -> Result<(), CoreError> {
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

/// Formats Unix epoch seconds into ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`) without extra crates.
pub fn unix_secs_to_iso8601(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Howard Hinnant's civil-from-days algorithm.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Returns the current host's [`DeviceKind`] based on target OS.
pub fn host_device_kind() -> DeviceKind {
    if cfg!(target_os = "windows") {
        DeviceKind::Windows
    } else if cfg!(target_os = "macos") {
        DeviceKind::Macos
    } else if cfg!(target_os = "android") {
        DeviceKind::Android
    } else if cfg!(target_os = "ios") {
        DeviceKind::Ios
    } else {
        DeviceKind::Linux
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601_formatting_matches_known_timestamps() {
        assert_eq!(unix_secs_to_iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(unix_secs_to_iso8601(1_797_940_800), "2026-12-22T12:00:00Z");
    }
}

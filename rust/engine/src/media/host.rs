//! Joins the phones' streams to this computer: camera, microphone, sound, game controller.
//!
//! The session tells the host which roles are on and hands over the `rtc.*` messages. The host
//! opens and closes streams and reports back through [`HostOut`].

mod shows;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::{mpsc, watch};
use yfph_core::clock::{now_ms, Stamps};
use yfph_core::message::Message;
use yfph_core::model::{AppFailure, DeviceId, FailureCode, JsonMap, RoleId, RoleRun, RoleStatus};

use crate::gamepad::{Pad, PadSession, PadState};
use crate::media::cam_out::{CamOut, CamPlan, CamReport, CamWish, OpenCam};
use crate::media::codec::VideoContent;
use crate::media::director::{Pip, PipCorner};
use crate::media::ear::{chirp, find, Ear, EarWish};
use crate::media::frame::Frame;
use crate::media::framing::rotate_i420;
use crate::media::fx::CameraLook;
use crate::media::loopback::Loopback;
use crate::media::mic_out::{MicOut, MicReport, OpenMic};
use crate::media::peer::PeerOptions;
use crate::media::preview::i420_to_rgba;
use crate::media::rtc::{Handlers, Receiver, SendPlan, Sender, Shot, SoundSender, StreamState};
use crate::media::screen::extra::OpenExtra;
use crate::media::screen::shared::smaller;
use crate::media::screen::shared::Screens;
use crate::media::screen::{OpenScreen, Place, ScreenSource};
use crate::media::speaker::Speaker;
use crate::media::voice::{MicMode, MicSettings};
use crate::media::voicefx::Voice;
use crate::media::MediaError;
use crate::session::PreviewFrame;
use crate::vcam::VCamError;
use crate::vmic::VMicError;

pub type OpenLoopback = Arc<dyn Fn(bool) -> Result<Box<dyn Loopback>, MediaError> + Send + Sync>;
pub type OpenPad = Arc<dyn Fn() -> Result<Box<dyn Pad>, AppFailure> + Send + Sync>;
pub type FindPlace = Arc<dyn Fn(&ScreenSource) -> Option<Place> + Send + Sync>;

/// The parts of this computer the host uses. Tests bring their own.
#[derive(Clone)]
pub struct Parts {
    pub cam: OpenCam,
    pub mic: OpenMic,
    /// `true` asks for this computer's speakers to stay silent.
    pub loopback: OpenLoopback,
    pub pad: OpenPad,
    pub screen: OpenScreen,
    pub extra: OpenExtra,
    /// Where a screen or window is on the whole desktop.
    pub place: FindPlace,
    pub mic_used_by: Arc<dyn Fn() -> Option<String> + Send + Sync>,
    pub models: PathBuf,
    /// Folders with backgrounds: those of the app, then the person's own.
    pub backgrounds: Vec<PathBuf>,
    pub sounds: PathBuf,
    pub peer: PeerOptions,
}

/// Where the host sends things.
pub trait HostOut: Send + Sync {
    fn send(&self, to: &DeviceId, msg: Message);
    /// Extra facts about a running role: who uses it, or what is missing on this computer.
    fn note(
        &self,
        id: &DeviceId,
        role: RoleId,
        used_by: Option<String>,
        problem: Option<AppFailure>,
    );
    fn levels(&self, role: RoleId, v: Vec<f64>);
    fn preview(&self, f: PreviewFrame);
    fn change(&self, id: &DeviceId, role: RoleId, settings: JsonMap);
    fn notice(&self, text: String);
}

type Key = (DeviceId, String);

/// Somebody who shows an avatar instead of themselves.
struct Mask {
    /// What the phone sees.
    face: watch::Receiver<Option<Shot>>,
    /// What other apps see.
    drawn: watch::Sender<Option<Shot>>,
}

enum Slot {
    /// The answer is being made. Messages wait here.
    Opening(u64, Vec<Message>),
    In(u64, Arc<Receiver>),
    Out(u64, Arc<Sender>),
}

impl Slot {
    fn turn(&self) -> u64 {
        match self {
            Slot::Opening(n, _) | Slot::In(n, _) | Slot::Out(n, _) => *n,
        }
    }
}

struct SoundOut {
    to: Arc<Mutex<HashMap<DeviceId, Ear>>>,
    /// Whether this computer's own speakers are silent meanwhile.
    quiet: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl Drop for SoundOut {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What a phone that watches a room brings.
#[derive(Clone)]
pub struct Watching {
    pub video: watch::Receiver<Option<Shot>>,
    pub since: Instant,
}

/// Gets the sound of phones that watch: one channel of 48 kHz.
pub type WatchSound = Arc<dyn Fn(&DeviceId, &[f32]) + Send + Sync>;

#[derive(Default)]
struct State {
    watching: HashMap<DeviceId, Watching>,
    watch_sound: Option<WatchSound>,
    dictate_sound: Option<WatchSound>,
    order_sound: Option<WatchSound>,
    /// Pictures of a face that moves the mouse.
    heads: HashMap<DeviceId, watch::Receiver<Option<Shot>>>,
    masks: HashMap<DeviceId, Mask>,
    /// Phones that listen to a phone that watches.
    listeners: HashMap<DeviceId, (DeviceId, SoundSender)>,
    slots: HashMap<Key, Slot>,
    turn: u64,
    roles: BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>>,
    sound_out: Option<SoundOut>,
    speaker: Option<Arc<Speaker>>,
    /// Pictures of a phone's own screen.
    screens: HashMap<DeviceId, watch::Receiver<Option<Shot>>>,
    shows: shows::Shows,
    mic_levels: HashMap<DeviceId, (f32, Option<Instant>)>,
    mic_used_by: Option<String>,
    mic_problem: Option<VMicError>,
}

pub struct MediaHost {
    parts: Parts,
    out: Arc<dyn HostOut>,
    cam: CamOut,
    mic: Arc<MicOut>,
    screens: Screens,
    state: Mutex<State>,
    rt: tokio::runtime::Handle,
    me: Weak<MediaHost>,
}

struct Report(Weak<MediaHost>, Arc<dyn HostOut>);

impl CamReport for Report {
    fn preview(&self, f: PreviewFrame) {
        self.1.preview(f);
    }

    fn camera_state(&self, used_by: Option<String>, problem: Option<VCamError>) {
        let Some(h) = self.0.upgrade() else { return };
        let problem = problem.map(|p| cam_failure(&p));
        for role in CAMERAS {
            for id in h.cameras(role) {
                self.1.note(&id, role, used_by.clone(), problem.clone());
            }
        }
    }

    fn cut_to(&self, id: &str) {
        let Some(h) = self.0.upgrade() else { return };
        let mut m = JsonMap::new();
        m.insert("active".to_owned(), Value::String(id.to_owned()));
        h.direct(&m);
    }

    fn notice(&self, text: String) {
        self.1.notice(text);
    }
}

impl MicReport for Report {
    fn mic_level(&self, id: &DeviceId, rms: f32) {
        let Some(h) = self.0.upgrade() else { return };
        h.on_mic_level(id, rms);
    }

    fn mic_state(&self, problem: Option<VMicError>) {
        let Some(h) = self.0.upgrade() else { return };
        h.lock().mic_problem.clone_from(&problem);
        h.tell_mic();
    }
}

impl MediaHost {
    pub fn start(parts: Parts, out: Arc<dyn HostOut>) -> Arc<Self> {
        let rt = tokio::runtime::Handle::current();
        let host = Arc::new_cyclic(|me: &Weak<Self>| {
            let report = Arc::new(Report(me.clone(), Arc::clone(&out)));
            Self {
                cam: CamOut::start(
                    Arc::clone(&parts.cam),
                    parts.models.clone(),
                    parts.backgrounds.clone(),
                    Arc::clone(&report) as Arc<dyn CamReport>,
                ),
                mic: MicOut::start(Arc::clone(&parts.mic), report),
                screens: Screens::new(Arc::clone(&parts.screen)),
                parts,
                out,
                state: Mutex::new(State::default()),
                rt,
                me: me.clone(),
            }
        });
        let weak = Arc::downgrade(&host);
        host.rt.spawn(async move {
            let mut every = tokio::time::interval(Duration::from_secs(2));
            loop {
                every.tick().await;
                let Some(h) = weak.upgrade() else { return };
                h.look_who_listens().await;
            }
        });
        host
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn camera(&self) -> &CamOut {
        &self.cam
    }

    pub fn microphone(&self) -> &Arc<MicOut> {
        &self.mic
    }

    /// Changes what all cameras share: which one is shown, the small picture, cuts and fades.
    pub fn direct(&self, patch: &JsonMap) {
        for role in CAMERAS {
            for id in self.cameras(role) {
                self.out.change(&id, role, patch.clone());
            }
        }
    }

    pub fn watch_previews(&self, who: &str, ids: HashSet<DeviceId>) {
        self.cam.watch(who, ids);
    }

    /// Phones whose `role` is on or on its way.
    fn live(&self, role: RoleId) -> Vec<DeviceId> {
        self.lock()
            .roles
            .iter()
            .filter(|(_, r)| r.get(&role).is_some_and(|s| is_live(s.run)))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Those of them whose picture other apps see.
    fn cameras(&self, role: RoleId) -> Vec<DeviceId> {
        let g = self.lock();
        let on = |r: &BTreeMap<RoleId, RoleStatus>| {
            r.get(&role)
                .is_some_and(|s| is_live(s.run) && is_seen(role, s))
        };
        g.roles
            .iter()
            .filter(|(_, r)| on(r))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Follows the roles. Called after every change; doing nothing twice is fine.
    pub fn sync(&self, roles: &BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>>) {
        let before = std::mem::replace(&mut self.lock().roles, roles.clone());
        if before == *roles {
            return;
        }
        self.cam.set_plan(cam_plan(roles));
        let mics: BTreeMap<_, _> = roles
            .iter()
            .filter_map(|(id, r)| {
                let s = r.get(&RoleId::Mic).filter(|s| is_wanted(s.run))?;
                Some((id.clone(), mic_wish(&s.settings)))
            })
            .collect();
        if let Some(s) = roles
            .values()
            .filter_map(|r| r.get(&RoleId::Mic))
            .find(|s| is_wanted(s.run))
        {
            self.mic.set_clip_volumes(
                num(&s.settings, "clip_call", 0.7),
                num(&s.settings, "clip_me", 0.4),
                flag(&s.settings, "duck", true),
            );
        }
        self.mic.set_on(mics);
        for (id, role, stream) in STREAMS.iter().flat_map(|(role, streams)| {
            let role = *role;
            roles.iter().flat_map(move |(id, r)| {
                let gone = r.get(&role).is_none_or(|s| !is_live(s.run));
                streams
                    .iter()
                    .filter(move |_| gone)
                    .map(move |s| (id.clone(), role, *s))
            })
        }) {
            if self
                .lock()
                .slots
                .remove(&(id.clone(), stream.to_owned()))
                .is_some()
            {
                log::debug!("closed {stream} of {role:?}");
            }
            if stream == "phone" {
                self.lock().screens.remove(&id);
            }
            if stream == "watch" {
                self.lock().watching.remove(&id);
            }
            if stream == "head" {
                self.lock().heads.remove(&id);
            }
            if stream == "avatar" {
                self.lock().masks.remove(&id);
            }
        }
        // A phone has one camera for all of these, so the next one may already be there.
        for id in before.keys() {
            let r = roles.get(id);
            let live = |role: &RoleId| r.and_then(|r| r.get(role)).is_some_and(|s| is_live(s.run));
            if !CAMERAS.iter().any(live) {
                self.cam.remove_source(id);
            }
        }
        for (id, r) in roles {
            let old = before.get(id);
            let hid = |r: Option<&BTreeMap<RoleId, RoleStatus>>| {
                let s = r.and_then(|r| r.get(&RoleId::Avatar));
                s.is_some_and(|s| is_live(s.run) && !is_seen(RoleId::Avatar, s))
            };
            if hid(Some(r)) && !hid(old) {
                // What was wrong with the webcam does not matter any more.
                self.out.note(id, RoleId::Avatar, None, None);
            }
            let on = |role: RoleId| r.get(&role).filter(|s| s.run == RoleRun::On);
            let was = |role: RoleId| {
                old.and_then(|o| o.get(&role))
                    .is_some_and(|s| s.run == RoleRun::On)
            };
            let from = |s: &RoleStatus| text(&s.settings, "source").map(str::to_owned);
            if let Some(room) = on(RoleId::PcSound).and_then(from) {
                if !was(RoleId::PcSound) {
                    self.send_room(id, DeviceId::from(room.as_str()));
                }
            } else if let (Some(s), false) = (on(RoleId::PcSound), was(RoleId::PcSound)) {
                self.send_sound(
                    id,
                    flag(&s.settings, "mute_pc", true),
                    EarWish::of(&s.settings),
                    is_timed(s),
                );
            } else if let Some(s) = on(RoleId::PcSound) {
                let then = old.and_then(|o| o.get(&RoleId::PcSound)).map(is_timed);
                if then != Some(is_timed(s)) {
                    // The first of several speakers, or the only one that is left.
                    self.close(id, "pcsound");
                    if let Some(to) = self.ears() {
                        to.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
                    }
                    let quiet = flag(&s.settings, "mute_pc", true);
                    self.send_sound(id, quiet, EarWish::of(&s.settings), is_timed(s));
                }
                if let Some(to) = self.ears() {
                    let mut g = to.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(e) = g.get_mut(id) {
                        e.set(EarWish::of(&s.settings));
                    }
                }
            }
            let hear = |s: &RoleStatus| flag(&s.settings, "monitor", false);
            let now = on(RoleId::Mic).is_some_and(hear);
            let then = old
                .and_then(|o| o.get(&RoleId::Mic))
                .is_some_and(|s| s.run == RoleRun::On && hear(s));
            if now != then {
                self.hear_me(id, now);
            }
        }
        let quiet = roles
            .values()
            .filter_map(|r| r.get(&RoleId::PcSound))
            .find(|s| s.run == RoleRun::On && text(&s.settings, "source").is_none())
            .map(|s| flag(&s.settings, "mute_pc", true));
        {
            let mut g = self.lock();
            g.listeners.retain(|id, _| {
                roles
                    .get(id)
                    .and_then(|r| r.get(&RoleId::PcSound))
                    .is_some_and(|s| s.run == RoleRun::On)
            });
            match quiet {
                None => g.sound_out = None,
                Some(q) => {
                    if let Some(s) = &g.sound_out {
                        s.quiet.store(q, Ordering::Relaxed);
                    }
                }
            }
        }
        if !roles
            .values()
            .any(|r| r.get(&RoleId::PhoneSound).is_some_and(|s| is_live(s.run)))
        {
            self.lock().speaker = None;
        }
        self.sync_shows(roles);
    }

    /// A phone left. Its streams are gone; the camera shows "reconnecting" if its role is paused.
    pub fn on_lost(&self, id: &DeviceId) {
        {
            let mut g = self.lock();
            g.slots.retain(|(d, _), _| d != id);
            g.watching.remove(id);
            g.heads.remove(id);
            g.masks.remove(id);
            g.listeners.remove(id);
        }
        self.end_shows_of(id);
        self.cam.remove_source(id);
        self.mic.hear_me(id, None);
    }

    pub fn on_rtc(&self, from: &DeviceId, msg: Message) {
        let stream = match &msg {
            Message::RtcOffer { s, .. }
            | Message::RtcAnswer { s, .. }
            | Message::RtcIce { s, .. }
            | Message::RtcClose { s, .. } => s.clone(),
            _ => return,
        };
        let key = (from.clone(), stream.clone());
        if let Message::RtcOffer { sdp, .. } = msg {
            self.take_offer(key, sdp);
            return;
        }
        let mut g = self.lock();
        let close = matches!(msg, Message::RtcClose { .. });
        // The goodbye of an older connection can come late.
        let mine = match g.slots.get_mut(&key) {
            Some(Slot::Opening(_, wait)) => {
                wait.push(msg);
                false
            }
            Some(Slot::In(_, r)) => {
                let mine = r.peer().is_mine(&msg);
                r.on_message(msg);
                mine
            }
            Some(Slot::Out(_, s)) => {
                let mine = s.peer.is_mine(&msg);
                s.on_message(msg);
                mine
            }
            None => false,
        };
        if close && mine {
            g.slots.remove(&key);
        }
    }

    fn next_turn(g: &mut State) -> u64 {
        g.turn += 1;
        g.turn
    }

    fn signals(&self, to: &DeviceId) -> mpsc::Sender<Message> {
        let (tx, mut rx) = mpsc::channel::<Message>(64);
        let (out, to) = (Arc::clone(&self.out), to.clone());
        self.rt.spawn(async move {
            while let Some(m) = rx.recv().await {
                out.send(&to, m);
            }
        });
        tx
    }

    fn take_offer(&self, key: Key, sdp: String) {
        let Some(role) = STREAMS
            .iter()
            .find(|(_, s)| s.contains(&key.1.as_str()))
            .map(|(r, _)| *r)
        else {
            return;
        };
        let turn = {
            let mut g = self.lock();
            let wanted = g
                .roles
                .get(&key.0)
                .and_then(|r| r.get(&role))
                .is_some_and(|s| s.run != RoleRun::Off);
            if !wanted {
                log::debug!("offer for {} refused: the role is off", key.1);
                return;
            }
            let turn = Self::next_turn(&mut g);
            g.slots.insert(key.clone(), Slot::Opening(turn, Vec::new()));
            turn
        };
        let Some(me) = self.me.upgrade() else { return };
        let out = self.signals(&key.0);
        self.rt.spawn(async move {
            let handlers = me.handlers(&key, role);
            let got = Receiver::start(&key.1, &sdp, out, me.parts.peer.clone(), handlers).await;
            let mut g = me.lock();
            if g.slots.get(&key).map(Slot::turn) != Some(turn) {
                return;
            }
            match got {
                Ok(r) => {
                    let r = Arc::new(r);
                    if let Some(Slot::Opening(_, wait)) =
                        g.slots.insert(key.clone(), Slot::In(turn, Arc::clone(&r)))
                    {
                        let bye = |m: &Message| {
                            matches!(m, Message::RtcClose { .. }) && r.peer().is_mine(m)
                        };
                        if wait.iter().any(bye) {
                            g.slots.remove(&key);
                            return;
                        }
                        for m in wait {
                            r.on_message(m);
                        }
                    }
                    drop(g);
                    me.opened(&key, &r);
                }
                Err(e) => {
                    log::warn!("{} did not open: {e}", key.1);
                    g.slots.remove(&key);
                    drop(g);
                    me.out.note(
                        &key.0,
                        role,
                        None,
                        Some(AppFailure::of(FailureCode::LinkLost)),
                    );
                }
            }
        });
    }

    fn opened(&self, key: &Key, r: &Receiver) {
        match key.1.as_str() {
            "cam" | "desk" => self.cam.add_source(key.0.clone(), r.video()),
            "watch" => {
                let w = Watching {
                    video: r.video(),
                    since: Instant::now(),
                };
                self.lock().watching.insert(key.0.clone(), w);
            }
            "head" => {
                self.lock().heads.insert(key.0.clone(), r.video());
            }
            "avatar" => {
                let (drawn, rx) = watch::channel(None);
                self.cam.add_source(key.0.clone(), rx);
                let face = r.video();
                let mask = Mask { face, drawn };
                self.lock().masks.insert(key.0.clone(), mask);
                self.give(&key.0, "mask", MASK, Handlers::default(), |_, _| {});
            }
            "phone" => {
                self.lock().screens.insert(key.0.clone(), r.video());
                self.show_phone(&key.0, r.video());
            }
            _ => {}
        }
    }

    /// The phones that watch a room right now.
    pub fn watching(&self) -> HashMap<DeviceId, Watching> {
        self.lock().watching.clone()
    }

    /// The settings of every phone whose `role` is on, coming, or waiting for the phone.
    pub fn wanted(&self, role: RoleId) -> Vec<(DeviceId, RoleStatus)> {
        let g = self.lock();
        let of = |r: &BTreeMap<RoleId, RoleStatus>| r.get(&role).cloned();
        g.roles
            .iter()
            .filter_map(|(id, r)| Some((id.clone(), of(r).filter(|s| is_wanted(s.run))?)))
            .collect()
    }

    /// Makes one more controller for games.
    pub fn pads(&self) -> OpenPad {
        Arc::clone(&self.parts.pad)
    }

    pub fn models(&self) -> PathBuf {
        self.parts.models.clone()
    }

    pub fn on_watch_sound(&self, to: WatchSound) {
        self.lock().watch_sound = Some(to);
    }

    /// Gets the voice of phones that dictate.
    pub fn on_dictate_sound(&self, to: WatchSound) {
        self.lock().dictate_sound = Some(to);
    }

    /// Gets the voice of phones that give orders.
    pub fn on_order_sound(&self, to: WatchSound) {
        self.lock().order_sound = Some(to);
    }

    /// The face in front of a phone, for easy control.
    pub fn head(&self, id: &DeviceId) -> Option<watch::Receiver<Option<Shot>>> {
        self.lock().heads.get(id).cloned()
    }

    /// The person behind an avatar.
    pub fn behind(&self, id: &DeviceId) -> Option<watch::Receiver<Option<Shot>>> {
        self.lock().masks.get(id).map(|m| m.face.clone())
    }

    /// Shows an avatar to other apps and to the phone.
    pub fn wear(&self, id: &DeviceId, f: Arc<Frame>) {
        let to = {
            let g = self.lock();
            let Some(m) = g.masks.get(id) else { return };
            let _ = m.drawn.send(Some(Shot {
                frame: Arc::clone(&f),
                rotation: 0,
                at: Instant::now(),
            }));
            match g.slots.get(&(id.clone(), "mask".to_owned())) {
                Some(Slot::Out(_, to)) => Some(Arc::clone(to)),
                _ => None,
            }
        };
        if let Some(v) = to.as_ref().and_then(|t| t.video.as_ref()) {
            v.push(Arc::new(smaller(&f, 960, None)));
        }
    }

    pub fn change(&self, id: &DeviceId, role: RoleId, patch: JsonMap) {
        self.out.change(id, role, patch);
    }

    /// Shows a picture to those who look at `name` right now.
    pub fn give_picture(&self, name: &DeviceId, f: &Frame, most: u32) {
        if self.cam.is_watched(name) {
            self.out.preview(i420_to_rgba(name, f, most));
        }
    }

    /// Lets this computer's own speakers play the sound of a phone.
    pub fn play_here(&self, mono: &[f32]) {
        if let Some(s) = self.speaker() {
            s.push_mono(mono);
        }
    }

    /// Sends the sound of the phone `room` to the phone `id`.
    fn send_room(&self, id: &DeviceId, room: DeviceId) {
        let who = id.clone();
        self.give(
            id,
            "pcsound",
            SOUND_ONLY,
            Handlers::default(),
            move |me, s| {
                if let Ok(sender) = SoundSender::new(Arc::clone(&s.peer), 96_000) {
                    me.lock().listeners.insert(who, (room, sender));
                }
            },
        );
    }

    fn hear_room(&self, room: &DeviceId, mono: &[f32]) {
        let tell = {
            let mut g = self.lock();
            let mut both: Option<Vec<f32>> = None;
            for (from, to) in g.listeners.values_mut() {
                if from == room {
                    let pcm = both.get_or_insert_with(|| {
                        mono.iter().flat_map(|s| [*s, *s]).collect::<Vec<f32>>()
                    });
                    let _ = to.push(pcm);
                }
            }
            g.watch_sound.clone()
        };
        if let Some(t) = tell {
            t(room, mono);
        }
    }

    /// The newest picture of a phone's screen, while it is shown here.
    pub fn phone_screen(&self, id: &DeviceId) -> Option<watch::Receiver<Option<Shot>>> {
        self.lock().screens.get(id).cloned()
    }

    /// Pictures of a phone's screen for the windows of this app that show it, under `phone:` and
    /// the id of the phone.
    fn show_phone(&self, id: &DeviceId, mut video: watch::Receiver<Option<Shot>>) {
        let me = self.me.clone();
        let name = DeviceId::from(format!("phone:{}", id.as_str()).as_str());
        self.rt.spawn(async move {
            while video.changed().await.is_ok() {
                let shot = video.borrow_and_update().clone();
                let Some(h) = me.upgrade() else { return };
                if !h.cam.is_watched(&name) {
                    // Whoever looks later gets a picture at once.
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    video.mark_changed();
                    continue;
                }
                let Some(s) = shot else { continue };
                let n = name.clone();
                let made = tokio::task::spawn_blocking(move || {
                    let f = smaller(&s.frame, 1_280, None);
                    match s.rotation {
                        0 => i420_to_rgba(&n, &f, 1_280),
                        by => i420_to_rgba(&n, &rotate_i420(&f, by), 1_280),
                    }
                });
                if let Ok(p) = made.await {
                    h.out.preview(p);
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        });
    }

    fn handlers(self: &Arc<Self>, key: &Key, role: RoleId) -> Handlers {
        let id = key.0.clone();
        let state = {
            let (me, key) = (Arc::downgrade(self), key.clone());
            Some(Box::new(move |s: StreamState| {
                log::debug!("{}: {s:?}", key.1);
                let _ = &me;
                let _ = role;
            }) as Box<dyn FnMut(StreamState) + Send>)
        };
        match key.1.as_str() {
            "mic" => {
                let mic = Arc::clone(&self.mic);
                Handlers {
                    sound: Some(Box::new(move |pcm| mic.feed(&id, pcm, Instant::now()))),
                    state,
                    ..Default::default()
                }
            }
            "watch" => {
                let me = Arc::downgrade(self);
                Handlers {
                    sound: Some(Box::new(move |pcm| {
                        if let Some(me) = me.upgrade() {
                            me.hear_room(&id, pcm);
                        }
                    })),
                    state,
                    ..Default::default()
                }
            }
            "dictate" | "order" => {
                let me = Arc::downgrade(self);
                let order = key.1 == "order";
                Handlers {
                    sound: Some(Box::new(move |pcm| {
                        let to = me.upgrade().and_then(|m| {
                            let g = m.lock();
                            if order {
                                g.order_sound.clone()
                            } else {
                                g.dictate_sound.clone()
                            }
                        });
                        if let Some(t) = to {
                            t(&id, pcm);
                        }
                    })),
                    state,
                    ..Default::default()
                }
            }
            "phonesound" => {
                let me = Arc::downgrade(self);
                let mut last = 0u32;
                Handlers {
                    // A number that counts up, and then left and right in turn, 16 bits each.
                    data: Some(Box::new(move |d: &[u8]| {
                        let Some((n, pcm)) = d.split_first_chunk::<4>() else {
                            return;
                        };
                        let n = u32::from_le_bytes(*n);
                        // What was overtaken on the way is too late to be heard.
                        if n.wrapping_sub(last) > u32::MAX / 2 {
                            return;
                        }
                        last = n;
                        let pcm: Vec<f32> = pcm
                            .chunks_exact(2)
                            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0)
                            .collect();
                        if let Some(s) = me.upgrade().and_then(|m| m.speaker()) {
                            s.push_stereo(&pcm);
                        }
                    })),
                    state,
                    ..Default::default()
                }
            }
            "pad" => {
                let me = Arc::downgrade(self);
                let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
                let (k, open) = (key.clone(), Arc::clone(&self.parts.pad));
                let spawned = std::thread::Builder::new()
                    .name("game controller".to_owned())
                    .spawn(move || pad_loop(&me, &k, &open, &rx));
                if let Err(e) = spawned {
                    log::warn!("no thread for the controller: {e}");
                }
                Handlers {
                    data: Some(Box::new(move |d| {
                        let _ = tx.send(d.to_vec());
                    })),
                    state,
                    ..Default::default()
                }
            }
            _ => Handlers {
                state,
                ..Default::default()
            },
        }
    }

    fn speaker(&self) -> Option<Arc<Speaker>> {
        let mut g = self.lock();
        if g.speaker.is_none() {
            g.speaker = Speaker::open()
                .map_err(|e| log::warn!("speakers: {e}"))
                .ok()
                .map(Arc::new);
        }
        g.speaker.clone()
    }

    /// Opens a stream this computer sends. `then` runs when the offer is out.
    fn give(
        &self,
        id: &DeviceId,
        stream: &'static str,
        plan: SendPlan,
        handlers: Handlers,
        then: impl FnOnce(&Arc<Self>, Arc<Sender>) + Send + 'static,
    ) {
        let key = (id.clone(), stream.to_owned());
        let turn = {
            let mut g = self.lock();
            let turn = Self::next_turn(&mut g);
            g.slots.insert(key.clone(), Slot::Opening(turn, Vec::new()));
            turn
        };
        let Some(me) = self.me.upgrade() else { return };
        let out = self.signals(id);
        self.rt.spawn(async move {
            let got = Sender::start(stream, plan, out, me.parts.peer.clone(), handlers).await;
            let mut g = me.lock();
            if g.slots.get(&key).map(Slot::turn) != Some(turn) {
                return;
            }
            match got {
                Ok(s) => {
                    let s = Arc::new(s);
                    if let Some(Slot::Opening(_, wait)) =
                        g.slots.insert(key, Slot::Out(turn, Arc::clone(&s)))
                    {
                        for m in wait {
                            s.on_message(m);
                        }
                    }
                    drop(g);
                    then(&me, s);
                }
                Err(e) => {
                    log::warn!("{stream} did not open: {e}");
                    g.slots.remove(&key);
                }
            }
        });
    }

    pub fn close(&self, id: &DeviceId, stream: &str) {
        self.lock().slots.remove(&(id.clone(), stream.to_owned()));
    }

    fn ears(&self) -> Option<Arc<Mutex<HashMap<DeviceId, Ear>>>> {
        self.lock().sound_out.as_ref().map(|o| Arc::clone(&o.to))
    }

    fn send_sound(&self, id: &DeviceId, quiet: bool, wish: EarWish, timed: bool) {
        let who = id.clone();
        if timed {
            let out = Arc::clone(&self.out);
            let post = Box::new(move |m| out.send(&who, m));
            self.listen(id.clone(), Ear::timed(post, wish), quiet);
            return;
        }
        self.give(
            id,
            "pcsound",
            SOUND_ONLY,
            Handlers::default(),
            move |me, s| {
                let Ok(sender) = SoundSender::new(Arc::clone(&s.peer), 160_000) else {
                    return;
                };
                me.listen(who, Ear::call(sender, wish), quiet);
            },
        );
    }

    /// One more phone that hears this computer.
    fn listen(&self, who: DeviceId, ear: Ear, quiet: bool) {
        if let Some(to) = self.ears() {
            to.lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(who, ear);
        } else {
            let to = Arc::new(Mutex::new(HashMap::from([(who, ear)])));
            self.capture(to, quiet);
        }
    }

    /// Takes this computer's sound and gives it to every listening phone.
    fn capture(&self, to: Arc<Mutex<HashMap<DeviceId, Ear>>>, quiet: bool) {
        let stop = Arc::new(AtomicBool::new(false));
        let quiet = Arc::new(AtomicBool::new(quiet));
        self.lock().sound_out = Some(SoundOut {
            to: Arc::clone(&to),
            quiet: Arc::clone(&quiet),
            stop: Arc::clone(&stop),
        });
        let (open, me) = (Arc::clone(&self.parts.loopback), self.me.clone());
        let spawned = std::thread::Builder::new()
            .name("computer sound".to_owned())
            .spawn(move || sound_loop(&open, &me, &to, &quiet, &stop));
        if let Err(e) = spawned {
            log::warn!("no thread for the computer's sound: {e}");
        }
    }

    /// Lets every phone play a tone in turn while one of them listens, and gives the phones that
    /// are early a wait. Takes about two seconds for each phone; call it from a thread.
    pub fn line_up(&self, listener: &DeviceId) -> Result<usize, AppFailure> {
        let no = |s: &str| AppFailure::new(FailureCode::NotSupported, s, None);
        let to = self
            .ears()
            .ok_or_else(|| no("Turn on at least two phones as speakers."))?;
        let with = |f: &mut dyn FnMut(&DeviceId, &mut Ear)| {
            let mut g = to.lock().unwrap_or_else(|e| e.into_inner());
            for (id, e) in g.iter_mut() {
                f(id, e);
            }
        };
        let mut phones = Vec::new();
        with(&mut |id, e| {
            phones.push(id.clone());
            e.test(Some(Vec::new()));
        });
        if phones.len() < 2 {
            with(&mut |_, e| e.test(None));
            return Err(no("Turn on at least two phones as speakers."));
        }
        let tone = chirp();
        let mut heard = Vec::new();
        for p in &phones {
            std::thread::sleep(Duration::from_millis(150));
            with(&mut |id, e| {
                if id == p {
                    e.test(Some(tone.clone()));
                }
            });
            let Some(rec) = self.mic.record(listener, Duration::from_millis(1_600)) else {
                with(&mut |_, e| e.test(None));
                return Err(no("Turn on the mic of this phone, so that it can listen."));
            };
            if let Some(at) = find(&rec, &tone) {
                heard.push((p.clone(), at as f64 / 48.0));
            }
        }
        with(&mut |_, e| e.test(None));
        if heard.len() < 2 {
            return Err(no(
                "The phones were too quiet to hear. Turn them up and try again.",
            ));
        }
        let last = heard.iter().map(|h| h.1).fold(0.0, f64::max);
        for (id, ms) in &heard {
            let mut m = JsonMap::new();
            m.insert("delay_ms".to_owned(), Value::from((last - ms).round()));
            self.out.change(id, RoleId::PcSound, m);
        }
        Ok(heard.len())
    }

    fn hear_me(&self, id: &DeviceId, on: bool) {
        if !on {
            self.mic.hear_me(id, None);
            self.close(id, "me");
            return;
        }
        let who = id.clone();
        self.give(id, "me", SOUND_ONLY, Handlers::default(), move |me, s| {
            if let Ok(sender) = SoundSender::new(Arc::clone(&s.peer), 96_000) {
                me.mic.hear_me(&who, Some(sender));
            }
        });
    }

    /// How loud it is, for the bars on the phone.
    pub fn tell_level(&self, id: &DeviceId, role: RoleId, rms: f32) {
        let v = vec![meter(rms)];
        self.out.levels(role, v.clone());
        self.out.send(id, Message::Levels { role, v });
    }

    fn on_mic_level(&self, id: &DeviceId, rms: f32) {
        self.cam.level(id, rms);
        let show = {
            let mut g = self.lock();
            let l = g.mic_levels.entry(id.clone()).or_insert((0.0, None));
            l.0 = l.0.max(rms);
            if l.1.is_some_and(|t| t.elapsed() < Duration::from_millis(60)) {
                None
            } else {
                l.1 = Some(Instant::now());
                Some(std::mem::take(&mut l.0))
            }
        };
        if let Some(v) = show {
            self.tell_level(id, RoleId::Mic, v);
        }
    }

    async fn look_who_listens(&self) {
        if self.live(RoleId::Mic).is_empty() {
            self.lock().mic_used_by = None;
            return;
        }
        let ask = Arc::clone(&self.parts.mic_used_by);
        let by = tokio::task::spawn_blocking(move || ask())
            .await
            .ok()
            .flatten();
        let changed = {
            let mut g = self.lock();
            let changed = g.mic_used_by != by;
            g.mic_used_by = by;
            changed
        };
        if changed {
            self.tell_mic();
        }
    }

    fn tell_mic(&self) {
        let (by, problem) = {
            let g = self.lock();
            (
                g.mic_used_by.clone(),
                g.mic_problem.as_ref().map(mic_failure),
            )
        };
        for id in self.live(RoleId::Mic) {
            self.out.note(&id, RoleId::Mic, by.clone(), problem.clone());
        }
    }
}

const SOUND_ONLY: SendPlan = SendPlan {
    video: None,
    sound: true,
    data: false,
    most_bits: 0,
};

/// An avatar on its way back to the phone.
const MASK: SendPlan = SendPlan {
    video: Some((VideoContent::Camera, 30)),
    sound: false,
    data: false,
    most_bits: 3_000_000,
};

/// The roles whose picture other apps see as a webcam.
const CAMERAS: [RoleId; 3] = [RoleId::Camera, RoleId::Scan, RoleId::Avatar];

/// Whether a phone plays together with others.
fn is_timed(s: &RoleStatus) -> bool {
    flag(&s.settings, "together", false)
}

/// An avatar can also be only data for other apps.
fn is_seen(role: RoleId, s: &RoleStatus) -> bool {
    role != RoleId::Avatar || text(&s.settings, "send_as") != Some("vtuber")
}

/// Which streams belong to which role.
const STREAMS: &[(RoleId, &[&str])] = &[
    (RoleId::Camera, &["cam"]),
    (RoleId::Scan, &["desk"]),
    (RoleId::Avatar, &["avatar", "mask"]),
    (RoleId::Watch, &["watch"]),
    (RoleId::Mic, &["mic", "me"]),
    (RoleId::Dictate, &["dictate"]),
    (RoleId::Access, &["head", "order"]),
    (RoleId::PcSound, &["pcsound"]),
    (RoleId::PhoneSound, &["phonesound"]),
    (RoleId::PhoneScreen, &["phone"]),
    (RoleId::Gamepad, &["pad"]),
];

fn is_live(run: RoleRun) -> bool {
    matches!(run, RoleRun::On | RoleRun::Starting)
}

/// Paused roles keep the virtual camera and microphone, so that a call does not lose them.
fn is_wanted(run: RoleRun) -> bool {
    matches!(run, RoleRun::On | RoleRun::Starting | RoleRun::Paused)
}

fn num(s: &JsonMap, key: &str, or: f32) -> f32 {
    s.get(key).and_then(Value::as_f64).map_or(or, |v| v as f32)
}

fn flag(s: &JsonMap, key: &str, or: bool) -> bool {
    s.get(key).and_then(Value::as_bool).unwrap_or(or)
}

fn text<'a>(s: &'a JsonMap, key: &str) -> Option<&'a str> {
    s.get(key).and_then(Value::as_str)
}

/// The size other apps get for a chosen sharpness.
fn cam_size(res: f32) -> (u32, u32) {
    match res as u32 {
        2_160.. => (3_840, 2_160),
        1_080.. => (1_920, 1_080),
        _ => (1_280, 720),
    }
}

fn cam_plan(roles: &BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>>) -> CamPlan {
    let mut plan = CamPlan::default();
    let cams: Vec<(&DeviceId, &RoleStatus)> = roles
        .iter()
        .filter_map(|(id, r)| {
            CAMERAS
                .iter()
                .filter_map(|role| r.get(role).filter(|s| is_seen(*role, s)))
                .find(|s| is_wanted(s.run))
                .map(|s| (id, s))
        })
        .collect();
    for (id, st) in &cams {
        let s = &st.settings;
        let look = serde_json::from_value(Value::Object(s.clone())).unwrap_or_else(|_| {
            // One odd value must not switch the whole look off.
            let mut clean = JsonMap::new();
            for (k, v) in s {
                let mut one = JsonMap::new();
                one.insert(k.clone(), v.clone());
                if serde_json::from_value::<CameraLook>(Value::Object(one)).is_ok() {
                    clean.insert(k.clone(), v.clone());
                }
            }
            serde_json::from_value(Value::Object(clean)).unwrap_or_default()
        });
        plan.on.insert(
            (*id).clone(),
            CamWish {
                look,
                mirror: flag(s, "mirror", false),
                zoom: num(s, "pc_zoom", 1.0),
                desk: corners(s.get("desk")),
            },
        );
        if let Some(a) = text(s, "active") {
            plan.active = Some(a.to_owned());
        }
        if let Some(p) = s.get("pip").and_then(Value::as_object) {
            if let Some(source) = text(p, "source") {
                plan.pip = Some(Pip {
                    source: source.to_owned(),
                    corner: match text(p, "corner") {
                        Some("tl") => PipCorner::TopLeft,
                        Some("tr") => PipCorner::TopRight,
                        Some("bl") => PipCorner::BottomLeft,
                        _ => PipCorner::BottomRight,
                    },
                    scale: num(p, "scale", 0.28),
                });
            }
        }
        plan.auto_cut |= flag(s, "auto_cut", false);
        plan.fade &= flag(s, "fade", true);
    }
    if shows::screen_cam(roles).is_some() {
        plan.on.insert(
            shows::SCREEN_CAM.to_owned(),
            CamWish {
                zoom: 1.0,
                ..CamWish::default()
            },
        );
    }
    if let Some((_, st)) = cams.first() {
        plan.size = cam_size(num(&st.settings, "res", 1080.0));
        plan.fps = (num(&st.settings, "fps", 30.0) as u32).clamp(15, 60);
    }
    plan
}

/// Eight numbers from 0 to 1: the corners from the top left with the clock.
fn corners(v: Option<&Value>) -> Option<yfph_core::page::Quad> {
    let n: Vec<f32> = v?
        .as_array()?
        .iter()
        .filter_map(|n| n.as_f64().map(|n| n.clamp(0.0, 1.0) as f32))
        .collect();
    let [a, b, c, d, e, f, g, h] = n[..] else {
        return None;
    };
    Some([(a, b), (c, d), (e, f), (g, h)])
}

fn mic_wish(s: &JsonMap) -> (MicSettings, Voice) {
    let muted = flag(s, "muted", false);
    let mode = match text(s, "mode") {
        Some("ptt") => MicMode::PushToTalk,
        Some("speak" | "voice" | "auto") => MicMode::WhenISpeak,
        _ => MicMode::Always,
    };
    let voice = s
        .get("voice_fx")
        .and_then(|v| serde_json::from_value::<Voice>(v.clone()).ok())
        .unwrap_or_else(Voice::me);
    (
        MicSettings {
            mode,
            muted,
            ptt_held: !muted,
            denoise: flag(s, "denoise", true),
            steady: flag(s, "steady", true),
            bass: num(s, "bass", 0.0),
            voice: num(s, "voice", 0.0),
            bright: num(s, "bright", 0.0),
            level: num(s, "level", 1.0),
        },
        voice,
    )
}

/// Loudness to what a meter shows: -54 dB is empty, 0 dB is full.
fn meter(rms: f32) -> f64 {
    if rms <= 0.0 {
        return 0.0;
    }
    f64::from(((20.0 * rms.log10() + 54.0) / 54.0).clamp(0.0, 1.0))
}

fn cam_failure(e: &VCamError) -> AppFailure {
    match e {
        VCamError::NeedsSetup(why) => AppFailure {
            message: why.clone(),
            ..AppFailure::of(FailureCode::NeedsSetup)
        },
        VCamError::NotSupported => AppFailure::of(FailureCode::NotSupported),
        VCamError::SizeMismatch { .. } | VCamError::Io(_) => AppFailure::of(FailureCode::InUse),
    }
}

fn mic_failure(e: &VMicError) -> AppFailure {
    match e {
        VMicError::NeedsSetup(why) => AppFailure {
            message: why.clone(),
            ..AppFailure::of(FailureCode::NeedsSetup)
        },
        VMicError::NotSupported => AppFailure::of(FailureCode::NotSupported),
        VMicError::Audio(_) => AppFailure::of(FailureCode::InUse),
    }
}

/// One controller: opened with the first packet, released when the phone goes quiet or away.
fn pad_loop(
    host: &Weak<MediaHost>,
    key: &Key,
    open: &OpenPad,
    rx: &std::sync::mpsc::Receiver<Vec<u8>>,
) {
    let mut pad: Option<PadSession<Box<dyn Pad>>> = None;
    let mut rumble = None;
    let mut told = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(d) => {
                let Some((seq, state)) = PadState::decode_packet(&d) else {
                    continue;
                };
                if pad.is_none() && !told {
                    told = true;
                    match open() {
                        Ok(p) => {
                            rumble = Some(p.rumble());
                            pad = Some(PadSession::new(p));
                        }
                        Err(f) => {
                            if let Some(h) = host.upgrade() {
                                h.out.note(&key.0, RoleId::Gamepad, None, Some(f));
                            }
                        }
                    }
                }
                if let Some(p) = pad.as_mut() {
                    p.feed(seq, state, Instant::now());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if let Some(p) = pad.as_mut() {
                    p.tick(Instant::now());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if let Some(r) = rumble.as_mut() {
            if r.has_changed().unwrap_or(false) {
                let (small, large) = *r.borrow_and_update();
                let Some(h) = host.upgrade() else { break };
                let to = match h.lock().slots.get(key) {
                    Some(Slot::In(_, rx)) => Some(Arc::clone(rx)),
                    _ => None,
                };
                if let Some(rx) = to {
                    rx.send_data(vec![small, large]);
                }
            }
        }
    }
    if let Some(p) = pad.as_mut() {
        p.release_all();
    }
}

fn sound_loop(
    open: &OpenLoopback,
    host: &Weak<MediaHost>,
    to: &Mutex<HashMap<DeviceId, Ear>>,
    quiet: &AtomicBool,
    stop: &AtomicBool,
) {
    let stopped = || stop.load(Ordering::Relaxed);
    let mut told = false;
    let mut buf = vec![0f32; 960];
    let mut loud = (0f32, 0f32);
    let mut shown = Instant::now();
    let mut stamps = Stamps::default();
    while !stopped() {
        let q = quiet.load(Ordering::Relaxed);
        let mut from = match open(q) {
            Ok(l) => l,
            Err(e) => {
                if !told {
                    told = true;
                    log::warn!("computer sound: {e}");
                    let Some(h) = host.upgrade() else { return };
                    let f = match e {
                        MediaError::NotSupported(_) => AppFailure::of(FailureCode::NotSupported),
                        _ => AppFailure::of(FailureCode::NoPermission),
                    };
                    for id in h.live(RoleId::PcSound) {
                        h.out.note(&id, RoleId::PcSound, None, Some(f.clone()));
                    }
                }
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        if told {
            told = false;
            if let Some(h) = host.upgrade() {
                for id in h.live(RoleId::PcSound) {
                    h.out.note(&id, RoleId::PcSound, None, None);
                }
            }
        }
        let mut empty = 0;
        let (mut quiet_ms, mut quiet_from) = (0, Instant::now());
        // Another choice about the speakers closes this one first, then opens it anew.
        while !stopped() && quiet.load(Ordering::Relaxed) == q {
            let n = from.read_stereo_48k(&mut buf);
            if n == 0 {
                // Nothing plays, or the sound device went away.
                empty += 1;
                if from.ended() || empty > 3_000 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
                // Phones hear silence too, or their sound would jump when it starts again.
                quiet_ms += quiet_from.elapsed().as_millis() as u64;
                quiet_from = Instant::now();
                while quiet_ms >= 10 {
                    quiet_ms -= 10;
                    let at = stamps.of(480, now_ms());
                    let mut g = to.lock().unwrap_or_else(|e| e.into_inner());
                    for e in g.values_mut() {
                        e.push(&[0.0; 960], at);
                    }
                }
                continue;
            }
            empty = 0;
            quiet_ms = 0;
            quiet_from = Instant::now();
            let at = stamps.of(n / 2, now_ms());
            for s in buf[..n].chunks(2) {
                loud.0 = loud.0.max(s[0].abs());
                loud.1 = loud.1.max(s.get(1).copied().unwrap_or(0.0).abs());
            }
            let mut g = to.lock().unwrap_or_else(|e| e.into_inner());
            for s in g.values_mut() {
                s.push(&buf[..n], at);
            }
            drop(g);
            if shown.elapsed() > Duration::from_millis(60) {
                shown = Instant::now();
                let v = vec![meter(loud.0), meter(loud.1)];
                loud = (0.0, 0.0);
                let Some(h) = host.upgrade() else { return };
                h.out.levels(RoleId::PcSound, v.clone());
                for id in h.live(RoleId::PcSound) {
                    h.out.send(
                        &id,
                        Message::Levels {
                            role: RoleId::PcSound,
                            v: v.clone(),
                        },
                    );
                }
            }
        }
    }
}

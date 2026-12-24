//! Phones that watch a pet, a baby or a home: what happened, films of it, talking back.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::watch;

use yfph_core::model::{AppFailure, CoreState, DeviceId, FailureCode, JsonMap, LinkStatus, RoleId};

use super::phone::{dated, free, Folders};
use super::watch::Watched;
use super::{failed, files, flag, in_background, text, Feature, Talk, Who};
use crate::media::host::MediaHost;
use crate::watch::clips::{Clip, Clips, MOST_BYTES};
use crate::watch::guard::{Guard, News, Setup, Times, What, Wish};
use crate::watch::Heard;

/// The name under which the picture of a phone that watches can be looked at.
pub fn picture_of(id: &DeviceId) -> DeviceId {
    format!("watch:{id}")
}

struct One {
    guard: Guard,
    name: String,
    night: bool,
    lost: bool,
    /// When the stream that it looks at began.
    since: Option<Instant>,
    low: bool,
    /// The phone left without saying so.
    gone: Option<Instant>,
}

/// News for every other phone. One that was away for a moment gets it when it is back.
struct Alert {
    /// Where it happened.
    phone: DeviceId,
    v: Value,
    at: Instant,
    got: HashMap<DeviceId, Instant>,
}

/// Later it is no news any more. The films tell what happened.
const NEWS: Duration = Duration::from_secs(120);
/// A link that breaks is noticed only after some seconds. What was sent just before did not arrive.
const NOTICED: Duration = Duration::from_secs(10);

/// `watch {on}` tells `{cams, clips}`. `watch.set {phone, patch}` changes light, lullaby and
/// alerts, `watch.say {phone, file}` plays a voice there, `watch.clip {id}` sends a film,
/// `watch.show {id}` opens it here, `watch.remove {id}` deletes it, and `watch.listen {phone, on}`
/// plays the room on this computer. Every device gets `watch.alert {id, phone, name, what, kind}`,
/// and may get the same one twice.
pub struct Rooms {
    talk: Talk,
    host: Weak<MediaHost>,
    state: watch::Receiver<CoreState>,
    to: Folders,
    models: PathBuf,
    clips: Arc<Mutex<Clips>>,
    all: Mutex<HashMap<DeviceId, One>>,
    /// Rooms that this computer's speakers play.
    here: Mutex<HashSet<DeviceId>>,
    page: Mutex<Option<Arc<Watched>>>,
    alerts: Mutex<Vec<Alert>>,
}

fn points(v: Option<&Value>) -> Vec<(f32, f32)> {
    let n: Vec<f32> = v
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|n| n.as_f64().map(|n| n as f32))
        .collect();
    n.chunks_exact(2).map(|p| (p[0], p[1])).collect()
}

fn wish(s: &JsonMap) -> Wish {
    let on = |k: &str| s.get(k).and_then(Value::as_bool).unwrap_or(true);
    Wish {
        movement: on("alert_movement"),
        sound: on("alert_sound"),
        area: points(s.get("area")),
        hears: match text(s, "mode") {
            "baby" => vec![Heard::Cry, Heard::Alarm],
            "home" => vec![Heard::Glass, Heard::Alarm, Heard::Bark],
            _ => vec![Heard::Bark, Heard::Meow, Heard::Cry, Heard::Alarm],
        },
    }
}

fn kind(w: What) -> &'static str {
    match w {
        What::Moved => "movement",
        What::Heard(Heard::Alarm) => "alarm",
        What::Heard(Heard::Glass) => "glass",
        What::Heard(Heard::Cry) => "cry",
        What::Heard(Heard::Bark) => "bark",
        What::Heard(Heard::Meow) => "meow",
    }
}

/// With so much battery or less, and no charger, somebody should know.
const LOW: u8 = 20;

impl Rooms {
    pub fn new(
        talk: &Talk,
        host: &Arc<MediaHost>,
        state: watch::Receiver<CoreState>,
        to: Folders,
        models: PathBuf,
    ) -> Arc<Self> {
        let clips = Clips::open(talk.dir.join("watch.json"), MOST_BYTES);
        let me = Arc::new(Self {
            talk: talk.clone(),
            host: Arc::downgrade(host),
            state,
            to,
            models,
            clips: Arc::new(Mutex::new(clips)),
            all: Mutex::default(),
            here: Mutex::default(),
            page: Mutex::default(),
            alerts: Mutex::default(),
        });
        let weak = Arc::downgrade(&me);
        host.on_watch_sound(Arc::new(move |id, pcm| {
            let Some(me) = weak.upgrade() else { return };
            if let Some(o) = me.lock().get(id) {
                o.guard.hear(pcm);
            }
            let here = me
                .here
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .contains(id);
            if let (true, Some(h)) = (here, me.host.upgrade()) {
                h.play_here(pcm);
            }
        }));
        let weak = Arc::downgrade(&me);
        let page = Watched::new(talk, "watch", Duration::from_secs(1), move || {
            weak.upgrade().map_or(Value::Null, |me| me.tell())
        });
        *me.page.lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
        let weak = Arc::downgrade(&me);
        talk.rt.spawn(async move {
            let mut every = tokio::time::interval(Duration::from_millis(500));
            loop {
                every.tick().await;
                let Some(me) = weak.upgrade() else { return };
                me.follow();
                me.deliver();
            }
        });
        me
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<DeviceId, One>> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Starts and ends guards the way the roles say, and gives them new streams.
    fn follow(self: &Arc<Self>) {
        let Some(host) = self.host.upgrade() else {
            return;
        };
        let wanted: HashMap<_, _> = host.wanted(RoleId::Watch).into_iter().collect();
        let streams = host.watching();
        let state = self.state.borrow().clone();
        let mut low = Vec::new();
        let mut lost = Vec::new();
        {
            let mut all = self.lock();
            all.retain(|id, o| {
                if wanted.contains_key(id) {
                    o.gone = None;
                    return true;
                }
                // Its role ends with the connection. Only a phone that is still here was stopped
                // by a person.
                let here = state
                    .devices
                    .iter()
                    .any(|d| d.id == *id && d.link == LinkStatus::Connected);
                let gone = *o.gone.get_or_insert_with(Instant::now);
                if here || o.lost {
                    return false;
                }
                if gone.elapsed() > Duration::from_secs(60) {
                    lost.push((id.clone(), o.name.clone()));
                    return false;
                }
                true
            });
            for (id, st) in &wanted {
                let device = state.devices.iter().find(|d| d.id == *id);
                let name = device.map_or_else(|| "Phone".to_owned(), |d| d.name.clone());
                if !all.contains_key(id) {
                    let Some(guard) = self.guard(id, &host) else {
                        continue;
                    };
                    all.insert(
                        id.clone(),
                        One {
                            guard,
                            name: name.clone(),
                            night: false,
                            lost: false,
                            since: None,
                            low: false,
                            gone: None,
                        },
                    );
                }
                let Some(o) = all.get_mut(id) else { continue };
                o.name.clone_from(&name);
                o.guard.set(wish(&st.settings));
                if let Some(w) = streams.get(id) {
                    if o.since != Some(w.since) {
                        o.since = Some(w.since);
                        o.guard.look(w.video.clone());
                    }
                }
                let ask = st.settings.get("alert_battery") != Some(&Value::Bool(false));
                if let Some(d) = device.filter(|_| ask) {
                    let empty = !d.charging && d.battery.is_some_and(|b| b <= LOW);
                    if empty && !o.low {
                        low.push((id.clone(), name, d.battery.unwrap_or(LOW)));
                    }
                    // A little more than the limit, so that it is not told at every percent.
                    o.low = empty || (o.low && !d.charging);
                }
            }
        }
        for (id, name, b) in low {
            self.alert(&id, &name, &format!("The battery is at {b}%"), "battery");
        }
        for (id, name) in lost {
            self.alert(&id, &name, "It stopped watching", "lost");
        }
    }

    fn guard(self: &Arc<Self>, id: &DeviceId, host: &Arc<MediaHost>) -> Option<Guard> {
        let (me, who) = (Arc::downgrade(self), id.clone());
        let (view, name) = (Arc::downgrade(host), picture_of(id));
        let dir = self.to.films.join("Watch");
        Guard::start(Setup {
            models: self.models.clone(),
            path: Box::new(move || free(&dir, &dated("Watch"), "mp4")),
            tell: Box::new(move |n| {
                if let Some(me) = me.upgrade() {
                    me.news(&who, n);
                }
            }),
            show: Box::new(move |f| {
                if let Some(h) = view.upgrade() {
                    h.give_picture(&name, f, 640);
                }
            }),
            times: Times::default(),
        })
        .map_err(|e| log::warn!("no thread to watch: {e}"))
        .ok()
    }

    fn news(&self, id: &DeviceId, n: News) {
        let name = {
            let mut all = self.lock();
            let Some(o) = all.get_mut(id) else {
                // The last film of a guard that was stopped just now.
                drop(all);
                if let News::Filmed { .. } = n {
                    self.keep("Phone".to_owned(), n);
                }
                return;
            };
            match &n {
                News::Night(on) => o.night = *on,
                News::Lost => o.lost = true,
                News::Back => o.lost = false,
                _ => {}
            }
            o.name.clone()
        };
        match n {
            News::Alert(w) => self.alert(id, &name, w.words(), kind(w)),
            News::Lost => self.alert(id, &name, "It stopped watching", "lost"),
            News::Back => self.alert(id, &name, "It is watching again", "back"),
            News::Filmed { .. } => self.keep(name, n),
            News::Night(_) => {}
        }
    }

    fn keep(&self, name: String, n: News) {
        let News::Filmed {
            what,
            kind,
            at,
            secs,
            path,
        } = n
        else {
            return;
        };
        let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
        let mut g = self.clips.lock().unwrap_or_else(|e| e.into_inner());
        g.add(Clip {
            id: format!("{at:x}{secs:x}"),
            name,
            what,
            kind: kind.to_owned(),
            at,
            secs,
            path,
            bytes,
        });
    }

    fn alert(&self, id: &DeviceId, name: &str, what: &str, kind: &str) {
        let n = chrono::Utc::now().timestamp_micros();
        let v = json!({ "id": format!("{n:x}"), "phone": id, "name": name, "what": what, "kind": kind });
        self.talk.tell(&String::new(), "watch.alert", v.clone());
        self.alerts().push(Alert {
            phone: id.clone(),
            v,
            at: Instant::now(),
            got: HashMap::new(),
        });
        self.deliver();
    }

    fn alerts(&self) -> std::sync::MutexGuard<'_, Vec<Alert>> {
        self.alerts.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Sends the news to every phone that did not get it yet.
    fn deliver(&self) {
        let mut all = self.alerts();
        all.retain(|a| a.at.elapsed() < NEWS);
        if all.is_empty() {
            return;
        }
        let hub = &self.talk.hub;
        let here: Vec<DeviceId> = self
            .state
            .borrow()
            .devices
            .iter()
            .filter(|d| {
                d.link == LinkStatus::Connected && !d.kind.is_computer() && hub.is_linked(&d.id)
            })
            .map(|d| d.id.clone())
            .collect();
        for a in all.iter_mut() {
            for d in here.iter().filter(|d| **d != a.phone) {
                if !a.got.contains_key(d) {
                    a.got.insert(d.clone(), Instant::now());
                    self.talk.tell(d, "watch.alert", a.v.clone());
                }
            }
        }
    }

    fn tell(&self) -> Value {
        let Some(host) = self.host.upgrade() else {
            return Value::Null;
        };
        let state = self.state.borrow().clone();
        let all = self.lock();
        let cams: Vec<Value> = host
            .wanted(RoleId::Watch)
            .into_iter()
            .map(|(id, st)| {
                let d = state.devices.iter().find(|d| d.id == id);
                let o = all.get(&id);
                json!({
                    "id": id,
                    "name": d.map(|d| d.name.as_str()),
                    "battery": d.and_then(|d| d.battery),
                    "charging": d.is_some_and(|d| d.charging),
                    "night": o.is_some_and(|o| o.night),
                    "lost": o.is_some_and(|o| o.lost),
                    "set": st.settings,
                })
            })
            .collect();
        drop(all);
        let clips: Vec<Value> = self
            .clips
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .newest(60)
            .into_iter()
            .map(|c| {
                json!({
                    "id": c.id, "name": c.name, "what": c.what, "kind": c.kind,
                    "at": c.at, "secs": c.secs,
                })
            })
            .collect();
        json!({ "cams": cams, "clips": clips })
    }

    fn clip(&self, id: &str) -> Result<Clip, AppFailure> {
        let g = self.clips.lock().unwrap_or_else(|e| e.into_inner());
        g.get(id)
            .filter(|c| c.path.is_file())
            .cloned()
            .ok_or_else(|| failed(FailureCode::NotFound, "That film is not there any more."))
    }
}

/// Only what other devices may change on a phone that watches.
const MAY: [&str; 8] = [
    "light",
    "lullaby_end",
    "lullaby",
    "mode",
    "area",
    "alert_movement",
    "alert_sound",
    "alert_battery",
];

/// The feature, as the others know it.
pub struct Watching(pub Arc<Rooms>);

impl Feature for Watching {
    fn topic(&self) -> &'static str {
        "watch"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let me = Arc::clone(&self.0);
        let page = me.page.lock().unwrap_or_else(|e| e.into_inner()).clone();
        match topic {
            "watch" => {
                if let Some(p) = page {
                    p.on(from, &v);
                }
            }
            "watch.set" => {
                let Some(host) = me.host.upgrade() else {
                    return;
                };
                let patch: JsonMap = v
                    .get("patch")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter(|(k, _)| MAY.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                host.change(&DeviceId::from(text(&v, "phone")), RoleId::Watch, patch);
                me.talk.answer(from, topic, &v, Ok(Value::Null));
            }
            "watch.listen" => {
                let id = DeviceId::from(text(&v, "phone"));
                let mut g = me.here.lock().unwrap_or_else(|e| e.into_inner());
                if flag(&v, "on") {
                    g.insert(id);
                } else {
                    g.remove(&id);
                }
            }
            "watch.say" | "watch.clip" | "watch.show" | "watch.remove" => {
                let (who, what) = (from.clone(), topic.to_owned());
                in_background(&self.0.talk, from, topic, v, move |v| {
                    let io =
                        |e: std::io::Error| failed(FailureCode::NotFound, format!("Not read: {e}"));
                    match what.as_str() {
                        "watch.say" => {
                            let dir = me.talk.dir.join("said");
                            let at = files::take(&me.talk, text(v, "file"), &dir, "voice.m4a")?;
                            let bytes = std::fs::read(&at).map_err(io);
                            let _ = std::fs::remove_file(&at);
                            let to = DeviceId::from(text(v, "phone"));
                            files::send(&me.talk, &to, "watch.voice", text(v, "file"), &bytes?);
                        }
                        "watch.clip" => {
                            let c = me.clip(text(v, "id"))?;
                            let bytes = std::fs::read(&c.path).map_err(io)?;
                            files::send(&me.talk, &who, "watch.film", &c.id, &bytes);
                        }
                        "watch.show" => {
                            let c = me.clip(text(v, "id"))?;
                            crate::apps::system::open(&c.path.to_string_lossy())
                                .map_err(|e| failed(FailureCode::NotSupported, e))?;
                        }
                        _ => {
                            let mut g = me.clips.lock().unwrap_or_else(|e| e.into_inner());
                            g.remove(text(v, "id"));
                        }
                    }
                    Ok(Value::Null)
                });
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        for a in self.0.alerts().iter_mut() {
            if a.got.get(who).is_some_and(|t| t.elapsed() < NOTICED) {
                a.got.remove(who);
            }
        }
        let page = self
            .0
            .page
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(p) = page {
            p.gone(who);
        }
        if who.is_empty() {
            self.0
                .here
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
        }
    }
}

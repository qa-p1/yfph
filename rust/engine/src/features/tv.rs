//! TVs in the network: a remote on the phone, and photos, films and screens on the TV.
//!
//! `tv {on}` tells the page everything. All other topics go to one thread, because a TV can take
//! seconds to answer and wants one thing after the other.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::watch::Watched;
use super::{failed, files, flag, home, in_background, number, text, Feature, Talk, Who};
use crate::media::framing::rotate_i420;
use crate::media::host::MediaHost;
use crate::media::screen::shared::{View, Wish};
use crate::media::screen::ScreenSource;
use crate::session::{load_json_or_default, write_json_atomic};
use crate::tv::live::Live;
use crate::tv::serve::{mime, Shelf};
use crate::tv::{
    android, cast, dlna, find, kind_name, lg, net, roku, samsung, App, Did, Key, Media, Player,
    PlayerKind, Remote, RemoteKind, Trouble, TvInfo,
};

const FILE: &str = "tvs.json";
/// Nobody looks for a new TV more often than this.
const LOOK: Duration = Duration::from_secs(4);

type Parts = (Option<Box<dyn Remote>>, Option<Box<dyn Player>>);

/// Finds TVs and opens connections to them. Tests bring their own.
pub trait World: Send + Sync {
    fn look(&self, wait: Duration) -> Vec<TvInfo>;
    fn at(&self, ip: IpAddr) -> Option<TvInfo>;
    fn open(&self, t: &TvInfo, secret: Option<String>) -> Did<Parts>;
    fn mac(&self, ip: IpAddr) -> Option<String>;
    fn wake(&self, mac: &str);
}

pub struct Home {
    pub dir: PathBuf,
    pub name: String,
}

impl World for Home {
    fn look(&self, wait: Duration) -> Vec<TvInfo> {
        find::look(wait)
    }

    fn at(&self, ip: IpAddr) -> Option<TvInfo> {
        find::at(ip)
    }

    fn open(&self, t: &TvInfo, secret: Option<String>) -> Did<Parts> {
        let remote: Option<Box<dyn Remote>> = match t.remote {
            None => None,
            Some(RemoteKind::Roku) => Some(Box::new(roku::Roku::open(t.ip)?)),
            Some(RemoteKind::Samsung) => {
                Some(Box::new(samsung::Samsung::open(t.ip, &self.name, secret)?))
            }
            Some(RemoteKind::Lg) => Some(Box::new(lg::Lg::open(t.ip, secret)?)),
            Some(RemoteKind::Android) => {
                let me = android::Identity::load(&self.dir).map_err(Trouble::No)?;
                Some(Box::new(android::Android::open(t.ip, me, &self.name)?))
            }
        };
        let player: Option<Box<dyn Player>> = match &t.player {
            None => None,
            Some(PlayerKind::Roku) => Some(Box::new(roku::Roku::open(t.ip)?)),
            Some(PlayerKind::Dlna { play, sound }) => {
                Some(Box::new(dlna::Dlna::new(play.clone(), sound.clone())))
            }
            Some(PlayerKind::Cast { port }) => match cast::Cast::open(t.ip, *port) {
                Ok(c) => Some(Box::new(c)),
                // The keys still work.
                Err(_) if remote.is_some() => None,
                Err(e) => return Err(e),
            },
        };
        Ok((remote, player))
    }

    fn mac(&self, ip: IpAddr) -> Option<String> {
        net::mac_of(ip)
    }

    fn wake(&self, mac: &str) {
        use crate::apps::power::{parse_mac, send_wol};
        if let Some(Err(e)) = parse_mac(mac).map(send_wol) {
            log::debug!("tv: {e}");
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Known {
    info: TvInfo,
    /// What the TV gave us, so that it need not ask again.
    #[serde(default)]
    secret: Option<String>,
    #[serde(default)]
    mac: Option<String>,
    /// The apps that the person wants to see first.
    #[serde(default)]
    first: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    chosen: Option<String>,
    known: Vec<Known>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Stand {
    #[default]
    Off,
    Opening,
    Code,
    Allow,
    On,
}

impl Stand {
    fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Opening => "opening",
            Self::Code => "code",
            Self::Allow => "allow",
            Self::On => "on",
        }
    }
}

struct Showing {
    title: String,
    what: &'static str,
    plays: bool,
    /// Whose screen it is.
    who: Option<Who>,
    _live: Option<Arc<Live>>,
    _view: Option<View>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Showing {
    fn drop(&mut self) {
        if let Some(t) = &self.task {
            t.abort();
        }
    }
}

#[derive(Default)]
struct Inner {
    kept: Kept,
    found: Vec<TvInfo>,
    looking: bool,
    looked: Option<Instant>,
    stand: Stand,
    why: Option<String>,
    volume: Option<crate::tv::Volume>,
    exact: bool,
    apps: Vec<App>,
    can_press: bool,
    can_show: bool,
    showing: Option<Showing>,
}

struct Job {
    who: Who,
    topic: String,
    v: JsonMap,
}

pub struct Tvs {
    talk: Talk,
    page: Arc<Watched>,
    inner: Mutex<Inner>,
    jobs: Mutex<Sender<Job>>,
    world: Box<dyn World>,
    shelf: Mutex<Option<Shelf>>,
    host: Weak<MediaHost>,
}

fn grab<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn said(t: Trouble) -> AppFailure {
    match t {
        Trouble::Off => failed(FailureCode::LinkLost, "The TV does not answer. Is it on?"),
        Trouble::Code => failed(
            FailureCode::Refused,
            "Type the code that the TV shows first.",
        ),
        Trouble::Allow => failed(FailureCode::Refused, "Allow yfph on the TV first."),
        Trouble::No(why) => failed(FailureCode::NotSupported, why),
    }
}

/// The connection to the chosen TV. Only the thread has it.
#[derive(Default)]
struct Line {
    remote: Option<Box<dyn Remote>>,
    player: Option<Box<dyn Player>>,
    open: bool,
    /// When to try again after it did not answer. Never, when it said no.
    again: Option<Instant>,
    /// After it was woken it needs a while.
    hurry: Option<Instant>,
    sound: Option<Instant>,
    unwatched: Option<Instant>,
}

impl Tvs {
    pub fn new(talk: &Talk, world: Box<dyn World>, host: Weak<MediaHost>) -> Arc<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let me = Arc::new_cyclic(|weak: &Weak<Self>| {
            let w = weak.clone();
            let page = Watched::new(talk, "tv", Duration::from_millis(200), move || {
                w.upgrade().map_or(Value::Null, |m| m.show())
            });
            Self {
                talk: talk.clone(),
                page,
                inner: Mutex::new(Inner {
                    kept: load_json_or_default(&talk.dir, FILE),
                    ..Default::default()
                }),
                jobs: Mutex::new(tx),
                world,
                shelf: Mutex::default(),
                host,
            }
        });
        let weak = Arc::downgrade(&me);
        let thread = std::thread::Builder::new().name("tv".to_owned());
        if let Err(e) = thread.spawn(move || work(&weak, &rx)) {
            log::warn!("no thread for the TV: {e}");
        }
        me
    }

    /// Writes in the field that is open on the TV, for somebody who speaks to it.
    pub fn write(&self, s: &str) {
        let v = json!({ "s": s }).as_object().cloned().unwrap_or_default();
        let _ = grab(&self.jobs).send(Job {
            who: Who::default(),
            topic: "tv.text".to_owned(),
            v,
        });
    }

    fn save(&self, g: &Inner) {
        if let Err(e) = write_json_atomic(&self.talk.dir, FILE, &g.kept) {
            log::warn!("tv: {e}");
        }
    }

    fn show(&self) -> Value {
        let g = grab(&self.inner);
        let mut all: Vec<&TvInfo> = g.kept.known.iter().map(|k| &k.info).collect();
        all.extend(
            g.found
                .iter()
                .filter(|f| g.kept.known.iter().all(|k| k.info.id != f.id)),
        );
        let first = g
            .kept
            .known
            .iter()
            .find(|k| Some(&k.info.id) == g.kept.chosen.as_ref())
            .map(|k| k.first.clone())
            .unwrap_or_default();
        json!({
            "looking": g.looking,
            "tvs": all.iter().map(|t| json!({
                "id": t.id, "name": t.name, "kind": kind_name(t),
                "known": g.kept.known.iter().any(|k| k.info.id == t.id),
            })).collect::<Vec<_>>(),
            "at": g.kept.chosen,
            "state": if g.kept.chosen.is_none() { "none" } else { g.stand.name() },
            "why": g.why,
            "volume": g.volume.map(|v| v.level), "muted": g.volume.is_some_and(|v| v.muted),
            "exact": g.exact, "can_press": g.can_press, "can_show": g.can_show,
            "apps": g.apps, "first": first,
            "showing": g.showing.as_ref().map(|s| json!({
                "title": s.title, "what": s.what, "plays": s.plays,
            })),
        })
    }

    fn look(self: &Arc<Self>) {
        {
            let mut g = grab(&self.inner);
            let soon = g.looked.is_some_and(|t| t.elapsed() < LOOK * 3);
            if g.looking || soon {
                return;
            }
            g.looking = true;
        }
        self.page.poke();
        let me = Arc::clone(self);
        self.talk.rt.spawn_blocking(move || {
            let found = me.world.look(LOOK);
            {
                let mut g = grab(&me.inner);
                for f in &found {
                    // The router may have given it another address.
                    if let Some(k) = g.kept.known.iter_mut().find(|k| k.info.id == f.id) {
                        k.info = f.clone();
                    }
                }
                me.save(&g);
                g.found = found;
                g.looking = false;
                g.looked = Some(Instant::now());
            }
            me.page.poke();
        });
    }

    /// Keeps a TV that was chosen.
    fn choose(&self, info: TvInfo) {
        let mut g = grab(&self.inner);
        g.kept.chosen = Some(info.id.clone());
        match g.kept.known.iter_mut().find(|k| k.info.id == info.id) {
            Some(k) => k.info = info,
            None => g.kept.known.push(Known {
                info,
                secret: None,
                mac: None,
                first: Vec::new(),
            }),
        }
        g.why = None;
        g.apps.clear();
        g.volume = None;
        g.showing = None;
        self.save(&g);
    }

    fn chosen(&self) -> Option<Known> {
        let g = grab(&self.inner);
        let id = g.kept.chosen.as_ref()?;
        g.kept.known.iter().find(|k| k.info.id == *id).cloned()
    }

    fn change(&self, f: impl FnOnce(&mut Known)) {
        let mut g = grab(&self.inner);
        let id = g.kept.chosen.clone();
        if let Some(k) = g
            .kept
            .known
            .iter_mut()
            .find(|k| Some(&k.info.id) == id.as_ref())
        {
            f(k);
            self.save(&g);
        }
    }

    fn stand(&self, s: Stand, why: Option<String>) {
        {
            let mut g = grab(&self.inner);
            if g.stand == s && g.why == why {
                return;
            }
            g.stand = s;
            g.why = why;
        }
        self.page.poke();
    }

    fn open(&self, l: &mut Line) {
        let Some(k) = self.chosen() else { return };
        l.again = None;
        if l.hurry.is_none() {
            self.stand(Stand::Opening, None);
        }
        match self.world.open(&k.info, k.secret.clone()) {
            Ok((remote, player)) => {
                *l = Line {
                    remote,
                    player,
                    open: true,
                    ..Line::default()
                };
                {
                    let mut g = grab(&self.inner);
                    g.can_press = l.remote.is_some();
                    g.can_show = l.player.is_some();
                }
                if let Some(mac) = self.world.mac(k.info.ip) {
                    self.change(|k| k.mac = Some(mac));
                }
                self.tick(l);
            }
            Err(e) => self.lost(l, e),
        }
    }

    fn lost(&self, l: &mut Line, why: Trouble) {
        let hurry = l.hurry.filter(|t| t.elapsed() < Duration::from_secs(40));
        *l = Line {
            hurry,
            ..Line::default()
        };
        grab(&self.inner).showing = None;
        match why {
            Trouble::No(w) => self.stand(Stand::Off, Some(w)),
            _ => {
                let wait = if hurry.is_some() { 1 } else { 6 };
                l.again = Some(Instant::now() + Duration::from_secs(wait));
                if hurry.is_none() {
                    self.stand(Stand::Off, None);
                }
            }
        }
    }

    fn tick(&self, l: &mut Line) {
        if !l.open {
            return;
        }
        let mut stand = Stand::On;
        if let Some(r) = &mut l.remote {
            match r.tick() {
                Ok(()) => {}
                Err(Trouble::Code) => stand = Stand::Code,
                Err(Trouble::Allow) => stand = Stand::Allow,
                Err(e) => return self.lost(l, e),
            }
        }
        if let Some(p) = &mut l.player {
            if p.tick().is_err() {
                l.player = None;
                let mut g = grab(&self.inner);
                (g.can_show, g.showing) = (false, None);
                if l.remote.is_none() {
                    drop(g);
                    return self.lost(l, Trouble::Off);
                }
            }
        }
        let new = grab(&self.inner).stand != stand;
        self.stand(stand, None);
        if stand != Stand::On {
            return;
        }
        if new {
            let secret = l.remote.as_ref().and_then(|r| r.secret());
            self.change(|k| k.secret = secret.or(k.secret.take()));
        }
        if new || l.sound.is_none_or(|t| t.elapsed() > Duration::from_secs(3)) {
            l.sound = Some(Instant::now());
            let own = l.remote.as_mut().and_then(|r| r.volume());
            let volume = own.or_else(|| l.player.as_mut().and_then(|p| p.volume()));
            let apps = l.remote.as_mut().map(|r| r.apps()).unwrap_or_default();
            let mut g = grab(&self.inner);
            if g.volume != volume || g.apps != apps {
                (g.volume, g.apps) = (volume, apps);
                g.exact = volume.is_some();
                drop(g);
                self.page.poke();
            }
        }
    }

    fn with_remote<T>(
        &self,
        l: &mut Line,
        f: impl FnOnce(&mut dyn Remote) -> Did<T>,
    ) -> Result<T, AppFailure> {
        self.with(l, |l| match &mut l.remote {
            Some(r) => f(r.as_mut()),
            None => Err(Trouble::no(
                "This one has no remote, it can only show things.",
            )),
        })
    }

    fn with_player<T>(
        &self,
        l: &mut Line,
        f: impl FnOnce(&mut dyn Player) -> Did<T>,
    ) -> Result<T, AppFailure> {
        self.with(l, |l| match &mut l.player {
            Some(p) => f(p.as_mut()),
            None => Err(Trouble::no(
                "This TV cannot show things from other devices.",
            )),
        })
    }

    fn with<T>(&self, l: &mut Line, f: impl FnOnce(&mut Line) -> Did<T>) -> Result<T, AppFailure> {
        if !l.open {
            self.open(l);
        }
        if !l.open {
            let why = grab(&self.inner).why.clone();
            return Err(said(why.map_or(Trouble::Off, Trouble::No)));
        }
        match f(l) {
            Ok(v) => Ok(v),
            Err(Trouble::Off) => {
                self.lost(l, Trouble::Off);
                Err(said(Trouble::Off))
            }
            Err(e) => Err(said(e)),
        }
    }

    fn do_it(
        &self,
        l: &mut Line,
        who: &Who,
        topic: &str,
        v: &JsonMap,
    ) -> Result<Value, AppFailure> {
        match topic {
            "tv.use" => {
                let info = {
                    let g = grab(&self.inner);
                    let known = g.kept.known.iter().map(|k| &k.info);
                    let id = text(v, "id");
                    g.found.iter().chain(known).find(|t| t.id == id).cloned()
                };
                let info = info.ok_or_else(|| AppFailure::of(FailureCode::NotFound))?;
                self.choose(info);
                *l = Line::default();
                self.open(l);
            }
            "tv.add" => {
                let ip = text(v, "ip").trim().parse::<IpAddr>().map_err(|_| {
                    failed(
                        FailureCode::NotFound,
                        "Type an address like 192.168.1.40. The TV shows it in its network settings.",
                    )
                })?;
                let info = self.world.at(ip).ok_or_else(|| {
                    failed(
                        FailureCode::NotFound,
                        "No TV that yfph knows answers there.",
                    )
                })?;
                self.choose(info);
                *l = Line::default();
                self.open(l);
            }
            "tv.forget" => {
                {
                    let mut g = grab(&self.inner);
                    let id = text(v, "id");
                    g.kept.known.retain(|k| k.info.id != id);
                    if g.kept.chosen.as_deref() == Some(id) {
                        g.kept.chosen = None;
                        g.showing = None;
                        g.apps.clear();
                        *l = Line::default();
                    }
                    self.save(&g);
                }
                self.page.poke();
            }
            "tv.key" => {
                let k: Key = v
                    .get("k")
                    .and_then(|k| serde_json::from_value(k.clone()).ok())
                    .ok_or_else(|| AppFailure::of(FailureCode::NotSupported))?;
                if k == Key::Power && !l.open {
                    self.wake(l);
                    return Ok(Value::Null);
                }
                self.with_remote(l, |r| r.key(k))?;
                l.sound = l
                    .sound
                    .filter(|_| !matches!(k, Key::VolumeUp | Key::VolumeDown | Key::Mute));
            }
            "tv.text" => self.with_remote(l, |r| r.text(text(v, "s")))?,
            "tv.code" => {
                self.with_remote(l, |r| r.code(text(v, "code")))?;
                self.tick(l);
            }
            "tv.launch" => self.with_remote(l, |r| r.launch(text(v, "id")))?,
            "tv.first" => {
                let ids = v
                    .get("apps")
                    .and_then(|a| serde_json::from_value(a.clone()).ok());
                self.change(|k| k.first = ids.unwrap_or_default());
                self.page.poke();
            }
            "tv.volume" => {
                let to = number(v, "v").unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                self.with(l, |l| {
                    if let Some(p) = l.player.as_mut() {
                        if p.set_volume(to).is_ok() {
                            return Ok(());
                        }
                    }
                    let own = l.remote.as_mut().and_then(|r| r.set_volume(to));
                    own.unwrap_or_else(|| {
                        Err(Trouble::no("This TV only knows louder and quieter."))
                    })
                })?;
                if let Some(s) = grab(&self.inner).volume.as_mut() {
                    s.level = to;
                }
                self.page.poke();
            }
            "tv.show" => self.put(l, who, v)?,
            "tv.play" => {
                let on = flag(v, "on");
                self.with_player(l, |p| p.play(on))?;
                if let Some(s) = grab(&self.inner).showing.as_mut() {
                    s.plays = on;
                }
                self.page.poke();
            }
            "tv.jump" => self.with_player(l, |p| p.jump(number(v, "secs").unwrap_or(0.0)))?,
            "tv.stop" => {
                grab(&self.inner).showing = None;
                self.page.poke();
                self.with_player(l, |p| p.stop())?;
            }
            _ => return Err(AppFailure::of(FailureCode::NotSupported)),
        }
        Ok(Value::Null)
    }

    fn wake(&self, l: &mut Line) {
        if let Some(mac) = self.chosen().and_then(|k| k.mac) {
            for _ in 0..3 {
                self.world.wake(&mac);
            }
        }
        l.hurry = Some(Instant::now());
        l.again = Some(Instant::now());
        self.stand(Stand::Opening, None);
    }

    /// Puts a photo, a film or a screen on the TV.
    fn put(&self, l: &mut Line, who: &Who, v: &JsonMap) -> Result<(), AppFailure> {
        // The old one goes first, so that two screens are never made at once.
        grab(&self.inner).showing = None;
        let tv = self.chosen().ok_or_else(|| said(Trouble::Off))?.info.ip;
        let mut g = grab(&self.shelf);
        let shelf = match &mut *g {
            Some(s) => s,
            empty => {
                let s = Shelf::open().map_err(|e| {
                    log::warn!("tv shelf: {e}");
                    failed(
                        FailureCode::NotSupported,
                        "The TV cannot reach this computer.",
                    )
                })?;
                empty.insert(s)
            }
        };
        let far = || said(Trouble::no("The TV cannot reach this computer."));
        let screen = text(v, "screen");
        let (media, showing) = if screen.is_empty() {
            let name = text(v, "name").to_owned();
            let kind = mime(&name).ok_or_else(|| {
                failed(
                    FailureCode::NotSupported,
                    "TVs show JPG, PNG, GIF, MP4, MOV, MKV and WEBM files.",
                )
            })?;
            let dir = self.talk.dir.join("tv");
            let _ = std::fs::remove_dir_all(&dir);
            let path = files::take(&self.talk, text(v, "upload"), &dir, &name)?;
            let (path, kind) = upright(path, kind);
            let url = shelf.file(path, kind, tv).ok_or_else(far)?;
            let photo = kind.starts_with("image/");
            let title = name
                .rsplit_once('.')
                .map_or(name.as_str(), |n| n.0)
                .to_owned();
            (
                Media {
                    url,
                    mime: kind.to_owned(),
                    title: title.clone(),
                    live: false,
                },
                Showing {
                    title,
                    what: if photo { "photo" } else { "film" },
                    plays: true,
                    who: None,
                    _live: None,
                    _view: None,
                    task: None,
                },
            )
        } else {
            let parts = self.with_player(l, |p| Ok(p.wants_parts()))?;
            let (live, view, task) = self.screen(who, screen, v)?;
            let url = shelf.live(Arc::clone(&live), parts, tv).ok_or_else(far)?;
            let title = if screen == "pc" { "Computer" } else { "Phone" };
            (
                Media {
                    url,
                    mime: if parts {
                        "application/x-mpegurl"
                    } else {
                        "video/mpeg"
                    }
                    .to_owned(),
                    title: format!("{title} screen"),
                    live: true,
                },
                Showing {
                    title: format!("{title} screen"),
                    what: "screen",
                    plays: true,
                    who: (screen != "pc").then(|| who.clone()),
                    _live: Some(live),
                    _view: view,
                    task,
                },
            )
        };
        drop(g);
        self.with_player(l, |p| p.show(&media))?;
        grab(&self.inner).showing = Some(showing);
        self.page.poke();
        Ok(())
    }

    #[allow(clippy::type_complexity)]
    fn screen(
        &self,
        who: &Who,
        which: &str,
        v: &JsonMap,
    ) -> Result<(Arc<Live>, Option<View>, Option<tokio::task::JoinHandle<()>>), AppFailure> {
        const SIZE: (u32, u32) = (1_920, 1_080);
        let host = self
            .host
            .upgrade()
            .ok_or_else(|| AppFailure::of(FailureCode::NotSupported))?;
        if which == "pc" {
            let sound = crate::media::loopback::system_loopback(false);
            let live = Live::start(SIZE, sound.ok());
            let wish = Wish {
                fps: 30,
                most: 1_920,
                part: None,
            };
            let view = host.watch_screen(&ScreenSource::of(v), wish, live.sink());
            return Ok((live, Some(view), None));
        }
        // The phone began to send its screen a moment ago.
        let until = Instant::now() + Duration::from_secs(12);
        let mut from = loop {
            match host.phone_screen(who) {
                Some(r) => break r,
                None if Instant::now() > until => {
                    return Err(failed(
                        FailureCode::NotFound,
                        "The screen of the phone did not come.",
                    ))
                }
                None => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        let live = Live::start(SIZE, None);
        let to = live.sink();
        let task = self.talk.rt.spawn(async move {
            while from.changed().await.is_ok() {
                let shot = from.borrow_and_update().clone();
                let Some(s) = shot else { continue };
                if s.rotation == 0 {
                    to(s.frame);
                } else {
                    to(Arc::new(rotate_i420(&s.frame, s.rotation)));
                }
            }
        });
        Ok((live, None, Some(task)))
    }
}

/// Many TVs show a photo as it lies in the file, so it is turned here, and made not too large.
fn upright(path: PathBuf, kind: &'static str) -> (PathBuf, &'static str) {
    if !matches!(kind, "image/jpeg" | "image/png" | "image/webp") {
        return (path, kind);
    }
    let made = home::shrink(&path, 3_840, 2_160);
    let to = path.with_extension("jpg");
    match made.map(|b| write(&to, &b)) {
        Some(Ok(())) => (to, "image/jpeg"),
        _ => (path, kind),
    }
}

fn write(to: &Path, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(to, data)
}

fn work(me: &Weak<Tvs>, rx: &Receiver<Job>) {
    let mut l = Line::default();
    loop {
        let job = rx.recv_timeout(Duration::from_millis(150));
        let Some(me) = me.upgrade() else { return };
        match job {
            Ok(j) => {
                let got = me.do_it(&mut l, &j.who, &j.topic, &j.v);
                if let Err(f) = &got {
                    log::debug!("{}: {}", j.topic, f.message);
                }
                me.talk.answer(&j.who, &j.topic, &j.v, got);
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let busy = me.page.watched() || grab(&me.inner).showing.is_some();
        if busy {
            l.unwatched = None;
        } else if l.unwatched.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(60) {
            // Other remotes may use it then.
            if l.open {
                l = Line::default();
                me.stand(Stand::Off, None);
            }
            continue;
        }
        if l.open {
            me.tick(&mut l);
        } else if me.page.watched() && l.again.is_none_or(|t| Instant::now() >= t) {
            let refused = grab(&me.inner).why.is_some();
            if !refused {
                me.open(&mut l);
            }
        }
    }
}

/// The part that listens.
pub struct TvFeature(pub Arc<Tvs>);

impl Feature for TvFeature {
    fn topic(&self) -> &'static str {
        "tv"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        match topic {
            "tv" => {
                self.0.page.on(from, &v);
                if flag(&v, "on") {
                    self.0.look();
                }
            }
            "tv.look" => {
                grab(&self.0.inner).looked = None;
                let me = Arc::clone(&self.0);
                in_background(&self.0.talk, from, topic, v, move |_| {
                    me.look();
                    Ok(Value::Null)
                });
            }
            _ => {
                let job = Job {
                    who: from.clone(),
                    topic: topic.to_owned(),
                    v,
                };
                let _ = grab(&self.0.jobs).send(job);
            }
        }
    }

    fn on_gone(&self, who: &Who) {
        self.0.page.gone(who);
        let own = {
            let g = grab(&self.0.inner);
            g.showing
                .as_ref()
                .is_some_and(|s| s.who.as_ref() == Some(who))
        };
        if own {
            let _ = grab(&self.0.jobs).send(Job {
                who: who.clone(),
                topic: "tv.stop".to_owned(),
                v: JsonMap::new(),
            });
        }
    }
}

#[cfg(test)]
mod tests;

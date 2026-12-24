//! Screens of this computer that phones look at: second screen, remote control, games, drawing and
//! the video wall. Also the screen as one more camera.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use yfph_core::model::{AppFailure, DeviceId, JsonMap, RoleId, RoleRun, RoleStatus};

use super::{flag, is_wanted, num, text, Handlers, Key, MediaHost, SendPlan, Slot, State};
use crate::media::codec::VideoContent;
use crate::media::frame::{Frame, Shot};
use crate::media::framing::Rect;
use crate::media::rtc::StreamState;
use crate::media::screen::extra::{Extra, Spot};
use crate::media::screen::shared::{Shown, View, Wish};
use crate::media::screen::{Place, ScreenSource};

/// The camera that is this computer's screen.
pub const SCREEN_CAM: &str = "screen";

const SHOWN: &[(RoleId, &str)] = &[
    (RoleId::Screen, "screen"),
    (RoleId::Remote, "remote"),
    (RoleId::Stream, "game"),
    (RoleId::Draw, "draw"),
    (RoleId::Wall, "wall"),
];

/// What a phone wants to see.
#[derive(Debug, Clone, PartialEq)]
struct Ask {
    /// `None`: a screen of its own, this big.
    source: Option<ScreenSource>,
    size: (u32, u32),
    /// Where that screen stands on the desk.
    spot: Spot,
    /// An app whose windows always go there.
    keep: Option<String>,
    wish: Wish,
    bits: u64,
}

impl Ask {
    fn of(role: RoleId, s: &JsonMap) -> Option<Self> {
        // Drawing and the wall also work without this computer's screen.
        if !flag(s, "show", !matches!(role, RoleId::Draw | RoleId::Wall)) {
            return None;
        }
        let extra = role == RoleId::Screen && text(s, "mode") == Some("extend");
        let part = s.get("part").and_then(|v| v.as_object());
        Some(Self {
            source: (!extra).then(|| ScreenSource::of(s)),
            size: if extra {
                (num(s, "w", 1_920.0) as u32, num(s, "h", 1_080.0) as u32)
            } else {
                (0, 0)
            },
            spot: Spot::of(text(s, "side"), text(s, "beside")),
            keep: text(s, "keep").filter(|k| !k.is_empty()).map(str::to_owned),
            wish: Wish {
                fps: (num(s, "fps", 60.0) as u32).clamp(5, 60),
                most: num(s, "max_side", 0.0).max(0.0) as u32,
                part: part.map(|p| Rect {
                    x: num(p, "x", 0.0).clamp(0.0, 0.98),
                    y: num(p, "y", 0.0).clamp(0.0, 0.98),
                    w: num(p, "w", 1.0).clamp(0.02, 1.0),
                    h: num(p, "h", 1.0).clamp(0.02, 1.0),
                }),
            },
            bits: (num(s, "sharpness", 16.0).clamp(2.0, 40.0) * 1_000_000.0) as u64,
        })
    }

    /// Whether the open stream can stay.
    fn fits(&self, o: &Self) -> bool {
        self.source.is_some() == o.source.is_some()
            && self.size == o.size
            && self.wish.fps == o.wish.fps
    }
}

struct Show {
    turn: u64,
    ask: Ask,
    /// Known once the extra screen is there.
    source: Option<ScreenSource>,
    view: Option<View>,
    /// The extra screen goes away when the show ends.
    extra: Option<Extra>,
}

struct CamScreen {
    source: ScreenSource,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for CamScreen {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Default)]
pub(super) struct Shows {
    open: HashMap<Key, Show>,
    cam: Option<CamScreen>,
    places: HashMap<ScreenSource, (Instant, Option<Place>)>,
}

type Roles = BTreeMap<DeviceId, BTreeMap<RoleId, RoleStatus>>;

fn stream_role(stream: &str) -> Option<RoleId> {
    SHOWN.iter().find(|(_, s)| *s == stream).map(|(r, _)| *r)
}

/// Whether one of the cameras has the screen beside it, and which screen.
pub(super) fn screen_cam(roles: &Roles) -> Option<ScreenSource> {
    roles
        .values()
        .filter_map(|r| r.get(&RoleId::Camera))
        .find(|s| is_wanted(s.run) && flag(&s.settings, "with_screen", false))
        .map(|s| {
            s.settings
                .get("screen_source")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default()
        })
}

impl MediaHost {
    pub(super) fn sync_shows(&self, roles: &Roles) {
        let mut want: HashMap<Key, Ask> = HashMap::new();
        for (id, r) in roles {
            for (role, stream) in SHOWN {
                let on = r.get(role).filter(|s| s.run == RoleRun::On);
                if let Some(a) = on.and_then(|s| Ask::of(*role, &s.settings)) {
                    want.insert((id.clone(), (*stream).to_owned()), a);
                }
                if on.is_some() {
                    // So that the first touch already knows where it goes.
                    self.place(id, stream);
                }
            }
        }
        let gone: Vec<Key> = {
            let g = self.lock();
            let open = g.shows.open.iter();
            open.filter(|(k, s)| !want.get(*k).is_some_and(|a| a.fits(&s.ask)))
                .map(|(k, _)| k.clone())
                .collect()
        };
        for k in gone {
            self.end_show(&k);
        }
        for (key, ask) in want {
            self.show(key, ask);
        }
        self.sync_screen_cam(roles);
    }

    pub(super) fn end_shows_of(&self, id: &DeviceId) {
        let mine: Vec<Key> = {
            let g = self.lock();
            let keys = g.shows.open.keys();
            keys.filter(|k| k.0 == *id).cloned().collect()
        };
        for k in mine {
            self.end_show(&k);
        }
    }

    fn end_show(&self, key: &Key) {
        let old = {
            let mut g = self.lock();
            g.slots.remove(key);
            g.shows.open.remove(key)
        };
        // An extra screen can take a while to go.
        if let Some(s) = old {
            self.rt.spawn_blocking(move || drop(s));
        }
    }

    /// Opens a show, or follows a change of an open one.
    fn show(&self, key: Key, ask: Ask) {
        let turn = {
            let mut g = self.lock();
            if let Some(s) = g.shows.open.get_mut(&key) {
                if s.ask == ask {
                    return;
                }
                let old = std::mem::replace(&mut s.ask, ask.clone());
                if let Some(v) = &s.view {
                    v.set(ask.wish);
                }
                if old.spot != ask.spot {
                    if let Some(x) = &s.extra {
                        let (put, (x, y)) =
                            (Arc::clone(&x.put), ask.spot.corner(&x.others, x.size));
                        self.rt.spawn_blocking(move || put(x, y));
                    }
                }
                let moved = old.source != ask.source;
                if moved {
                    s.source = ask.source.clone();
                }
                if let Some(Slot::Out(_, to)) = g.slots.get(&key) {
                    to.set_most(ask.bits);
                }
                drop(g);
                if moved {
                    self.look(&key);
                }
                return;
            }
            let turn = Self::next_turn(&mut g);
            let show = Show {
                turn,
                ask: ask.clone(),
                source: ask.source.clone(),
                view: None,
                extra: None,
            };
            g.shows.open.insert(key.clone(), show);
            turn
        };
        if ask.source.is_some() {
            self.open_show(key, turn);
            return;
        }
        let Some(me) = self.me.upgrade() else { return };
        self.rt.spawn_blocking(move || {
            let made = (me.parts.extra)(ask.size.0, ask.size.1);
            let role = stream_role(&key.1).unwrap_or(RoleId::Screen);
            match made {
                Ok(x) => {
                    let mut g = me.lock();
                    let Some(s) = g.shows.open.get_mut(&key).filter(|s| s.turn == turn) else {
                        drop(g);
                        return;
                    };
                    let (put, (left, top)) =
                        (Arc::clone(&x.put), s.ask.spot.corner(&x.others, x.size));
                    s.source = Some(x.source.clone());
                    s.extra = Some(x);
                    drop(g);
                    put(left, top);
                    me.out.note(&key.0, role, None, None);
                    me.open_show(key.clone(), turn);
                    me.keep_windows(key, turn);
                }
                Err(f) => me.out.note(&key.0, role, None, Some(f)),
            }
        });
    }

    /// Brings the windows of the chosen app to the extra screen, also those that open later.
    fn keep_windows(&self, key: Key, turn: u64) {
        let me = self.me.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            let Some(h) = me.upgrade() else { return };
            let now = {
                let g = h.lock();
                let Some(s) = g.shows.open.get(&key).filter(|s| s.turn == turn) else {
                    return;
                };
                s.ask.keep.clone().zip(s.source.clone())
            };
            if let Some((app, screen)) = now {
                crate::media::screen::bring(&app, &screen);
            }
        });
    }

    fn open_show(&self, key: Key, turn: u64) {
        let mine = |g: &State| g.shows.open.get(&key).is_some_and(|s| s.turn == turn);
        let ask = {
            let g = self.lock();
            if !mine(&g) {
                return;
            }
            match g.shows.open.get(&key) {
                Some(s) => s.ask.clone(),
                None => return,
            }
        };
        let Some((_, stream)) = SHOWN.iter().find(|(_, s)| *s == key.1) else {
            return;
        };
        let plan = SendPlan {
            video: Some((VideoContent::Screen, ask.wish.fps)),
            sound: false,
            data: false,
            most_bits: ask.bits,
        };
        let (me, k) = (self.me.clone(), key.clone());
        let state = move |s: StreamState| {
            if s != StreamState::Closed {
                return;
            }
            // The network changed. Offer again while the phone still wants to look.
            let Some(h) = me.upgrade() else { return };
            let k = k.clone();
            let rt = h.rt.clone();
            rt.spawn(async move {
                tokio::time::sleep(Duration::from_secs(1)).await;
                h.open_show(k, turn);
            });
        };
        let handlers = Handlers {
            state: Some(Box::new(state)),
            ..Default::default()
        };
        self.give(&key.0.clone(), stream, plan, handlers, move |me, _| {
            me.look(&key);
        });
    }

    /// Points the show at its source.
    fn look(&self, key: &Key) {
        let (source, wish, to) = {
            let g = self.lock();
            let Some(s) = g.shows.open.get(key) else {
                return;
            };
            let Some(Slot::Out(_, to)) = g.slots.get(key) else {
                return;
            };
            let Some(source) = s.source.clone() else {
                return;
            };
            (source, s.ask.wish, Arc::downgrade(to))
        };
        let role = stream_role(&key.1).unwrap_or(RoleId::Screen);
        let (out, id) = (Arc::clone(&self.out), key.0.clone());
        let tap = self.screens.tap(&source);
        let view = self.rt.block_in(|| {
            View::start(
                tap,
                source,
                wish,
                move |f| {
                    if let Some(v) = to.upgrade().as_ref().and_then(|t| t.video.as_ref()) {
                        v.push(f);
                    }
                },
                move |e| out.note(&id, role, None, e.as_ref().map(AppFailure::from)),
            )
        });
        if let Some(s) = self.lock().shows.open.get_mut(key) {
            s.view = Some(view);
        }
    }

    /// The extra screens, each with the phone that it was made for.
    pub fn extras(&self) -> Vec<(DeviceId, String)> {
        let g = self.lock();
        let all = g.shows.open.iter();
        all.filter_map(|(key, s)| match &s.extra.as_ref()?.source {
            ScreenSource::Display(id) => Some((key.0.clone(), id.clone())),
            ScreenSource::Window(_) => None,
        })
        .collect()
    }

    /// Looks at a screen of this computer until the view is dropped.
    pub fn watch_screen(
        &self,
        source: &ScreenSource,
        wish: Wish,
        to: impl Fn(Arc<Frame>) + Send + 'static,
    ) -> View {
        let tap = self.screens.tap(source);
        self.rt
            .block_in(|| View::start(tap, source.clone(), wish, to, |_| {}))
    }

    /// Where on the whole desktop the things are that this phone sees and touches.
    pub fn place(&self, id: &DeviceId, stream: &str) -> Option<Place> {
        let role = stream_role(stream)?;
        let source = {
            let g = self.lock();
            let settings = &g.roles.get(id)?.get(&role)?.settings;
            if text(settings, "area") == Some("all") {
                return Some(Place::ALL);
            }
            let key = (id.clone(), stream.to_owned());
            match g.shows.open.get(&key) {
                // An extra screen that is not there yet.
                Some(s) => s.source.clone()?,
                None => ScreenSource::of(settings),
            }
        };
        let known = self.lock().shows.places.get(&source).copied();
        let fresh = known.is_some_and(|(t, _)| t.elapsed() < Duration::from_millis(500));
        if !fresh {
            let old = known.and_then(|k| k.1);
            let mut g = self.lock();
            g.shows.places.insert(source.clone(), (Instant::now(), old));
            drop(g);
            // Asking the system can be slow, and touches must not wait.
            let me = self.me.clone();
            self.rt.spawn_blocking(move || {
                let Some(h) = me.upgrade() else { return };
                let p = (h.parts.place)(&source);
                let mut g = h.lock();
                g.shows
                    .places
                    .retain(|_, (t, _)| t.elapsed() < Duration::from_secs(60));
                g.shows.places.insert(source, (Instant::now(), p));
            });
        }
        known.and_then(|k| k.1)
    }

    fn sync_screen_cam(&self, roles: &Roles) {
        let want = screen_cam(roles);
        let have = self.lock().shows.cam.as_ref().map(|c| c.source.clone());
        if want == have {
            return;
        }
        self.lock().shows.cam = None;
        self.cam.remove_source(&SCREEN_CAM.to_owned());
        let Some(source) = want else { return };
        let tap = self.screens.tap(&source);
        let (tx, rx) = tokio::sync::watch::channel(None);
        self.rt
            .block_in(|| self.cam.add_source(SCREEN_CAM.to_owned(), rx));
        let out = Arc::clone(&self.out);
        let task = self.rt.spawn(async move {
            let mut from = tap.look();
            from.mark_changed();
            loop {
                // A still screen is as alive as a moving one.
                let changed = tokio::time::timeout(Duration::from_secs(1), from.changed()).await;
                if matches!(changed, Ok(Err(_))) {
                    return;
                }
                let now = from.borrow_and_update().clone();
                match now {
                    Shown::Waiting => {}
                    Shown::Trouble(e) => {
                        if changed.is_ok() {
                            out.notice(e.to_string());
                        }
                    }
                    Shown::Picture(frame) => {
                        let _ = tx.send(Some(Shot {
                            frame,
                            rotation: 0,
                            at: Instant::now(),
                        }));
                    }
                }
            }
        });
        self.lock().shows.cam = Some(CamScreen { source, task });
    }
}

/// Runs something that starts tasks, also from a thread that is not one of tokio's.
trait BlockIn {
    fn block_in<T>(&self, f: impl FnOnce() -> T) -> T;
}

impl BlockIn for tokio::runtime::Handle {
    fn block_in<T>(&self, f: impl FnOnce() -> T) -> T {
        let _in = self.enter();
        f()
    }
}

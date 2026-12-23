//! Easy control: the head moves the mouse, a raised brow clicks, looking down scrolls, and spoken
//! orders do the rest. The big buttons and the switches of the phone send ordinary mouse events.
//!
//! The role `access` brings the picture of the face as the stream `head` and the voice as `order`.
//! Its settings: `head`, `eyes`, `voice`, `speed` (0 to 1), `hold` (milliseconds, 0: never).

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::watch;

use yfph_core::model::{AppFailure, DeviceId, FailureCode, JsonMap, MouseButton, RoleId, RoleRun};

use super::watch::Watched;
use super::{failed, flag, number, text, Feature, Press, Talk, TypeText, Who};
use crate::access::head::{Act, Head, Look, Wish};
use crate::access::named::{self, Hit};
use crate::access::orders::{read, Order};
use crate::apps::system;
use crate::input::InputSink;
use crate::media::frame::{Frame, Shot};
use crate::media::framing::rotate_i420;
use crate::media::host::MediaHost;
use crate::media::screen;
use crate::speech::ear::{can_hear, Ear, Whisper};
use crate::speech::listen::{Down, Listener};
use crate::speech::models::Models;
use crate::vision::face::{Reader, MOVES};

/// How long the parts stay in memory when nobody uses them.
const REST: Duration = Duration::from_secs(60);
/// The mouse moves this often between two pictures, so that it does not jump.
const STEP: Duration = Duration::from_millis(8);
/// One "scroll down".
const SCROLL: f32 = 360.0;

const BROWS: [&str; 3] = ["browInnerUp", "browOuterUpLeft", "browOuterUpRight"];
const DOWN: [&str; 2] = ["eyeLookDownLeft", "eyeLookDownRight"];
const UP: [&str; 2] = ["eyeLookUpLeft", "eyeLookUpRight"];

type Seen = Box<dyn FnMut(&Frame) -> Option<Look>>;
pub type Input = Arc<Mutex<Box<dyn InputSink>>>;

/// What easy control needs of the computer. Tests bring their own.
pub trait Desk: Send + Sync {
    /// The phone that is used, and its settings.
    fn who(&self) -> Option<(DeviceId, JsonMap)>;
    fn picture(&self, who: &DeviceId) -> Option<watch::Receiver<Option<Shot>>>;
    fn eyes(&self) -> Result<Seen, AppFailure>;
    fn ear(&self, model: PathBuf) -> Result<Box<dyn Ear>, AppFailure>;
    fn press(&self, name: &str) -> Option<Hit>;
    fn open(&self, app: &str) -> Result<(), String>;
    /// Turns the voice off again.
    fn quiet(&self, who: &DeviceId);
}

pub struct Computer {
    pub host: Weak<MediaHost>,
}

impl Desk for Computer {
    fn who(&self) -> Option<(DeviceId, JsonMap)> {
        let all = self.host.upgrade()?.wanted(RoleId::Access);
        let on = all.into_iter().find(|(_, s)| s.run == RoleRun::On);
        on.map(|(id, s)| (id, s.settings))
    }

    fn picture(&self, who: &DeviceId) -> Option<watch::Receiver<Option<Shot>>> {
        self.host.upgrade()?.head(who)
    }

    fn eyes(&self) -> Result<Seen, AppFailure> {
        let no = |e: String| {
            log::warn!("head pointer: {e}");
            failed(
                FailureCode::NotFound,
                "The part that sees a face is missing.",
            )
        };
        let models = self
            .host
            .upgrade()
            .map(|h| h.models())
            .ok_or_else(|| no("no media".into()))?;
        let mut r = Reader::open(&models).map_err(no)?;
        let at = |name: &str| MOVES.iter().position(|m| *m == name).unwrap_or(0);
        let brows = BROWS.map(at);
        let down = DOWN.map(at);
        let up = UP.map(at);
        Ok(Box::new(move |f| {
            let face = r.read(f)?;
            let turn = face.turn();
            let m = r.moves(&face)?;
            Some(Look {
                yaw: turn.yaw,
                pitch: turn.pitch,
                brow: m[brows[0]].max((m[brows[1]] + m[brows[2]]) / 2.0),
                down: (m[down[0]] + m[down[1]]) / 2.0,
                up: (m[up[0]] + m[up[1]]) / 2.0,
            })
        }))
    }

    fn ear(&self, model: PathBuf) -> Result<Box<dyn Ear>, AppFailure> {
        Whisper::open(&model).map(|w| Box::new(w) as Box<dyn Ear>)
    }

    fn press(&self, name: &str) -> Option<Hit> {
        named::press(name)
    }

    fn open(&self, app: &str) -> Result<(), String> {
        system::open_app(app)
    }

    fn quiet(&self, who: &DeviceId) {
        if let Some(h) = self.host.upgrade() {
            let off = JsonMap::from_iter([("voice".to_owned(), json!(false))]);
            h.change(who, RoleId::Access, off);
        }
    }
}

fn grab<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Inner {
    face: bool,
    ready: bool,
    brow: bool,
    waited: f32,
    middle: bool,
    hearing: bool,
    speaking: bool,
    said: String,
    did: String,
    /// What is in the way of the head, and of the voice.
    no_head: Option<String>,
    no_voice: Option<String>,
}

pub struct Access {
    page: Arc<Watched>,
    inner: Mutex<Inner>,
    desk: Box<dyn Desk>,
    models: Models,
    input: Input,
    keys: Press,
    write: TypeText,
    sound: Mutex<Sender<(DeviceId, Vec<f32>)>>,
}

impl Access {
    pub fn new(
        talk: &Talk,
        desk: Box<dyn Desk>,
        input: Input,
        keys: Press,
        write: TypeText,
    ) -> Arc<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let me = Arc::new_cyclic(|weak: &Weak<Self>| {
            let w = weak.clone();
            let page = Watched::new(talk, "access", Duration::from_millis(150), move || {
                w.upgrade().map_or(Value::Null, |m| m.show())
            });
            Self {
                page,
                inner: Mutex::default(),
                desk,
                models: Models::new(talk.dir.join("speech")),
                input,
                keys,
                write,
                sound: Mutex::new(tx),
            }
        });
        let named = |n: &str| std::thread::Builder::new().name(n.to_owned());
        let (a, b) = (Arc::downgrade(&me), Arc::downgrade(&me));
        for r in [
            named("head").spawn(move || see(&a)),
            named("orders").spawn(move || hear(&b, &rx)),
        ] {
            if let Err(e) = r {
                log::warn!("no thread for easy control: {e}");
            }
        }
        me
    }

    pub fn listen_to(self: &Arc<Self>, host: &MediaHost) {
        let weak = Arc::downgrade(self);
        host.on_order_sound(Arc::new(move |id, pcm| {
            if let Some(me) = weak.upgrade() {
                let _ = grab(&me.sound).send((id.clone(), pcm.to_vec()));
            }
        }));
    }

    fn show(&self) -> Value {
        let g = grab(&self.inner);
        let model = |id: &str| {
            let s = self.models.size(id);
            json!({ "id": id, "have": self.models.has(id), "mb": (s.all as f64 / 1e6).round() })
        };
        let models = ["quick", "better"].map(model);
        json!({
            "can": can_hear(), "face": g.face, "ready": g.ready, "brow": g.brow,
            "waited": (g.waited * 20.0).round() / 20.0,
            "hearing": g.hearing, "speaking": g.speaking, "said": g.said, "did": g.did,
            "no_head": g.no_head, "no_voice": g.no_voice,
            "models": models,
        })
    }

    fn click(&self, b: MouseButton, times: u32) {
        let mut i = grab(&self.input);
        for _ in 0..times {
            i.button(b, true);
            i.button(b, false);
        }
    }

    /// Does an order, and says what was done.
    fn obey(&self, who: &DeviceId, o: Order) -> String {
        let name = |s: &str| {
            let mut c = s.chars();
            c.next()
                .map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        };
        match o {
            Order::Click => {
                self.click(MouseButton::Left, 1);
                "Clicked".into()
            }
            Order::Double => {
                self.click(MouseButton::Left, 2);
                "Clicked twice".into()
            }
            Order::Right => {
                self.click(MouseButton::Right, 1);
                "Right click".into()
            }
            Order::Hold => {
                grab(&self.input).button(MouseButton::Left, true);
                "Holding. Say \"drop\" to let go".into()
            }
            Order::Drop => {
                grab(&self.input).button(MouseButton::Left, false);
                "Let go".into()
            }
            Order::Press(want) => match self.desk.press(&want) {
                Some(Hit::Pressed(n)) => format!("Clicked {n}"),
                Some(Hit::At(n, x, y)) => {
                    let (x, y) = on_desktop(x, y);
                    grab(&self.input).move_to(x, y);
                    self.click(MouseButton::Left, 1);
                    format!("Clicked {n}")
                }
                None => format!("Nothing here is called {}", name(&want)),
            },
            Order::Scroll(down) => {
                let by = if down { -SCROLL } else { SCROLL };
                // In parts, so that the eye can follow.
                for _ in 0..12 {
                    grab(&self.input).scroll(0.0, by / 12.0);
                    std::thread::sleep(STEP);
                }
                if down { "Down" } else { "Up" }.into()
            }
            Order::Page(down) => {
                (self.keys)(&[if down { 0x4E } else { 0x4B }]);
                if down { "Page down" } else { "Page up" }.into()
            }
            Order::Top | Order::Bottom => {
                let top = o == Order::Top;
                let mac = cfg!(target_os = "macos");
                (self.keys)(match (mac, top) {
                    (true, true) => &[0xE3, 0x52],
                    (true, false) => &[0xE3, 0x51],
                    (false, true) => &[0xE0, 0x4A],
                    (false, false) => &[0xE0, 0x4D],
                });
                if top { "To the top" } else { "To the bottom" }.into()
            }
            Order::Keys(k) => {
                (self.keys)(&k);
                "Done".into()
            }
            Order::Open(app) => match self.desk.open(&app) {
                Ok(()) => format!("Opened {}", name(&app)),
                Err(e) => e,
            },
            Order::Type(s) => {
                (self.write)(&s, 0);
                "Written".into()
            }
            Order::Stop => {
                self.desk.quiet(who);
                "Voice control is off".into()
            }
        }
    }

    fn change(&self, f: impl FnOnce(&mut Inner)) {
        f(&mut grab(&self.inner));
        self.page.poke();
    }
}

/// A point of the whole desktop as parts of it, 0 to 1.
fn on_desktop(x: f64, y: f64) -> (f64, f64) {
    let all = screen::displays();
    let left = all.iter().map(|d| d.x).min().unwrap_or(0);
    let top = all.iter().map(|d| d.y).min().unwrap_or(0);
    let (w, h) = super::edge::desktop();
    ((x - f64::from(left)) / w, (y - f64::from(top)) / h)
}

fn wish(s: &JsonMap) -> Wish {
    Wish {
        head: flag(s, "head"),
        eyes: flag(s, "eyes"),
        speed: number(s, "speed").unwrap_or(0.35) as f32,
        hold: (number(s, "hold").unwrap_or(0.0) / 1000.0) as f32,
    }
}

/// Looks at the face as long as somebody wants it.
fn see(me: &Weak<Access>) {
    let mut eyes: Option<Seen> = None;
    let mut used = Instant::now();
    let mut head = Head::default();
    let mut from: Option<(DeviceId, watch::Receiver<Option<Shot>>)> = None;
    let mut last: Option<Instant> = None;
    let mut seen: Option<Instant> = None;
    // What the mouse still has to go, and in how many steps.
    let (mut left, mut steps) = ((0.0f32, 0.0f32), 0u32);
    loop {
        let Some(me) = me.upgrade() else { return };
        let on = me.desk.who().map(|(id, s)| (id, wish(&s)));
        let Some((who, w)) = on.filter(|(_, w)| w.head || w.eyes) else {
            if from.take().is_some() || last.is_some() {
                (last, seen, steps) = (None, None, 0);
                head = Head::default();
                me.change(|g| {
                    (g.face, g.ready, g.brow, g.waited, g.no_head) =
                        (false, false, false, 0.0, None);
                });
            }
            if eyes.is_some() && used.elapsed() > REST {
                eyes = None;
            }
            drop(me);
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        used = Instant::now();
        if eyes.is_none() {
            match me.desk.eyes() {
                Ok(e) => eyes = Some(e),
                Err(f) => {
                    me.change(|g| g.no_head = Some(f.message));
                    drop(me);
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                }
            }
        }
        // A stream that opened again is a new one.
        let ended = |r: &watch::Receiver<Option<Shot>>| r.has_changed().is_err();
        if from.as_ref().is_none_or(|(id, r)| *id != who || ended(r)) {
            from = me.desk.picture(&who).map(|r| (who.clone(), r));
        }
        if std::mem::take(&mut grab(&me.inner).middle) {
            head.centre();
        }
        if steps > 0 {
            let part = (left.0 / steps as f32, left.1 / steps as f32);
            grab(&me.input).move_by(part.0, part.1);
            left = (left.0 - part.0, left.1 - part.1);
            steps -= 1;
        }
        let shot = from.as_mut().and_then(|(_, r)| {
            let new = r.has_changed().unwrap_or(false);
            new.then(|| r.borrow_and_update().clone()).flatten()
        });
        if seen.is_none_or(|t| t.elapsed() > Duration::from_millis(700)) {
            let was = std::mem::replace(&mut grab(&me.inner).face, false);
            if was {
                me.change(|g| (g.brow, g.waited) = (false, 0.0));
            }
        }
        let Some(shot) = shot else {
            drop(me);
            std::thread::sleep(STEP);
            continue;
        };
        let up;
        let f = if shot.rotation == 0 {
            &*shot.frame
        } else {
            up = rotate_i420(&shot.frame, shot.rotation);
            &up
        };
        let Some(look) = eyes.as_mut().and_then(|e| e(f)) else {
            last = Some(shot.at);
            continue;
        };
        seen = Some(Instant::now());
        let dt = last.map_or(0.033, |t| {
            shot.at.saturating_duration_since(t).as_secs_f32()
        });
        last = Some(shot.at);
        for a in head.see(look, dt, &w) {
            match a {
                Act::Move(x, y) => {
                    left = (left.0 + x, left.1 + y);
                    steps = 4;
                }
                Act::Click => {
                    // Where it is now is where it was meant.
                    (left, steps) = ((0.0, 0.0), 0);
                    me.click(MouseButton::Left, 1);
                }
                Act::Scroll(s) => grab(&me.input).scroll(0.0, -s),
            }
        }
        let mut g = grab(&me.inner);
        (g.face, g.ready, g.brow) = (true, head.is_ready(), head.brow_is_up());
        (g.waited, g.no_head) = (head.waited(&w), None);
    }
}

struct Voice {
    ear: (String, Box<dyn Ear>),
    listener: Listener,
    down: Down,
    used: Instant,
}

/// Waits for orders as long as somebody wants to give them.
fn hear(me: &Weak<Access>, rx: &Receiver<(DeviceId, Vec<f32>)>) {
    let mut v: Option<Voice> = None;
    loop {
        let first = match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(s) => Some(s),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Some(me) = me.upgrade() else { return };
        let on = me.desk.who().filter(|(_, s)| flag(s, "voice"));
        let Some((who, s)) = on else {
            if grab(&me.inner).hearing || grab(&me.inner).no_voice.is_some() {
                me.change(|g| (g.hearing, g.speaking, g.no_voice) = (false, false, None));
            }
            if v.as_ref().is_some_and(|v| v.used.elapsed() > REST) {
                v = None;
            }
            continue;
        };
        if v.is_none() {
            match open(&me) {
                Ok(new) => {
                    named::get_ready();
                    v = Some(new);
                }
                Err(f) => {
                    if grab(&me.inner).no_voice.as_ref() != Some(&f.message) {
                        me.change(|g| (g.hearing, g.no_voice) = (false, Some(f.message)));
                    }
                    continue;
                }
            }
        }
        let Some(v) = v.as_mut() else { continue };
        v.used = Instant::now();
        if !grab(&me.inner).hearing {
            v.listener = Listener::default();
            me.change(|g| (g.hearing, g.no_voice) = (true, None));
        }
        let mut pcm = Vec::new();
        for (id, p) in first.into_iter().chain(rx.try_iter()) {
            if id == who {
                pcm.extend(p);
            }
        }
        if pcm.is_empty() {
            continue;
        }
        let pcm = v.down.run(&pcm);
        let lang = Some(text(&s, "lang")).filter(|l| !l.is_empty() && *l != "auto");
        // Only whole sentences are orders, so nothing is tried in between.
        match v.listener.feed(&pcm, v.ear.1.as_mut(), lang, true) {
            Ok(all) => {
                for h in all.into_iter().filter(|h| h.done) {
                    let orders = read(&h.words.text, cfg!(target_os = "macos"));
                    let mut did = String::new();
                    for o in orders {
                        did = me.obey(&who, o);
                    }
                    me.change(|g| (g.said, g.did) = (h.words.text, did));
                }
            }
            Err(f) => me.change(|g| g.no_voice = Some(f.message)),
        }
        let speaking = v.listener.speaking();
        if grab(&me.inner).speaking != speaking {
            me.change(|g| g.speaking = speaking);
        }
    }
}

fn open(me: &Access) -> Result<Voice, AppFailure> {
    // Orders are short, so the quick one comes first.
    let model = ["quick", "better"].into_iter().find(|m| me.models.has(m));
    let model = model.ok_or_else(|| {
        failed(
            FailureCode::NeedsSetup,
            "The computer needs its speech model first.",
        )
    })?;
    let path = me.models.path(&format!("speech-{model}.bin"));
    Ok(Voice {
        ear: (model.to_owned(), me.desk.ear(path)?),
        listener: Listener::default(),
        down: Down::default(),
        used: Instant::now(),
    })
}

/// The part that listens to the page.
pub struct AccessFeature(pub Arc<Access>, pub Talk);

impl Feature for AccessFeature {
    fn topic(&self) -> &'static str {
        "access"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        match topic {
            "access" => self.0.page.on(from, &v),
            "access.middle" => {
                self.0.change(|g| (g.middle, g.ready) = (true, false));
                self.1.answer(from, topic, &v, Ok(json!({})));
            }
            _ => {
                let no = Err(AppFailure::of(FailureCode::NotSupported));
                self.1.answer(from, topic, &v, no);
            }
        }
    }

    fn on_gone(&self, who: &Who) {
        self.0.page.gone(who);
    }
}

#[cfg(test)]
mod tests;

//! One keyboard and mouse for all devices: who stands where, and both ends of the lead.
//!
//! `edge {on}` tells the page `{line, near, at, why, allow}`. `edge.set {order}` puts the devices in
//! a line and `edge.allow {on}` lets other computers lead this one. Between devices: `edge.ask`,
//! `edge.can {can}`, `edge.enter {side, at}`, `edge.do {…}`, `edge.leave`, `edge.out {side, at}`.

use std::collections::{HashMap, HashSet};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::watch;

use yfph_core::hub::Hub;
use yfph_core::model::{CoreState, DeviceId, FoundDevice, JsonMap, LinkStatus, SetupState};

use super::watch::Watched;
use super::{flag, number, text, Feature, Talk, Who};
use crate::discovery::Finder;
use crate::edge::{Capture, Do, Got, Line, Side, Visitor};
use crate::input::InputSink;
use crate::session::{load_json_or_default, write_json_atomic};

const FILE: &str = "edge.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// From left to right. This computer is `me`.
    order: Vec<String>,
    allow: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            order: vec![ME.to_owned()],
            allow: true,
        }
    }
}

const ME: &str = "me";

type Open = Box<dyn Fn(mpsc::Sender<Got>) -> Result<Box<dyn Capture>, &'static str> + Send + Sync>;

struct Lead {
    line: Line,
    cap: Option<Box<dyn Capture>>,
    why: Option<String>,
    kept: Kept,
    /// What a device said about being led.
    can: HashMap<DeviceId, bool>,
}

pub struct Edge {
    talk: Talk,
    state: watch::Receiver<CoreState>,
    sink: Arc<Mutex<Box<dyn InputSink>>>,
    lead: Mutex<Lead>,
    /// Another computer whose pointer is here.
    guest: Mutex<Option<(DeviceId, Visitor)>>,
    open: Open,
    finder: Option<Finder>,
    page: Mutex<Option<Arc<Watched>>>,
    size: Box<dyn Fn() -> (f64, f64) + Send + Sync>,
    /// The last answer of `size`, and when it was asked. Asking the system can be slow.
    desk: Mutex<((f64, f64), Option<Instant>)>,
}

fn grab<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The whole desktop, in the points that a mouse moves by.
pub fn desktop() -> (f64, f64) {
    let all = crate::media::screen::displays();
    let left = all.iter().map(|d| i64::from(d.x)).min();
    let top = all.iter().map(|d| i64::from(d.y)).min();
    let right = all
        .iter()
        .map(|d| i64::from(d.x) + i64::from(d.width))
        .max();
    let down = all
        .iter()
        .map(|d| i64::from(d.y) + i64::from(d.height))
        .max();
    match (left, top, right, down) {
        (Some(l), Some(t), Some(r), Some(b)) if r > l && b > t => ((r - l) as f64, (b - t) as f64),
        _ => (1920.0, 1080.0),
    }
}

fn message(got: &Got) -> Value {
    match got {
        Got::Move { dx, dy, .. } => json!({ "m": [dx, dy] }),
        Got::Wheel { dx, dy } => json!({ "w": [dx, dy] }),
        Got::Button { b, down } => json!({ "b": b, "d": down }),
        Got::Key { code, down, text } => json!({ "k": code, "d": down, "t": text }),
    }
}

fn pair(v: &JsonMap, key: &str) -> Option<(f32, f32)> {
    let a = v.get(key)?.as_array()?;
    Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32))
}

/// Many small moves in a row are one.
fn together(all: Vec<Got>) -> Vec<Got> {
    let mut out: Vec<Got> = Vec::with_capacity(all.len());
    for g in all {
        match (out.last_mut(), &g) {
            (
                Some(Got::Move { dx, dy, out: a }),
                Got::Move {
                    dx: x,
                    dy: y,
                    out: b,
                },
            ) if a.is_none() == b.is_none() => {
                *dx += x;
                *dy += y;
                *a = *b;
            }
            (Some(Got::Wheel { dx, dy }), Got::Wheel { dx: x, dy: y }) => {
                *dx += x;
                *dy += y;
            }
            _ => out.push(g),
        }
    }
    out
}

impl Edge {
    pub fn new(
        talk: &Talk,
        state: watch::Receiver<CoreState>,
        sink: Arc<Mutex<Box<dyn InputSink>>>,
        open: Open,
        size: Box<dyn Fn() -> (f64, f64) + Send + Sync>,
        finder: Option<Finder>,
    ) -> Arc<Self> {
        let me = Arc::new(Self {
            talk: talk.clone(),
            state,
            sink,
            lead: Mutex::new(Lead {
                line: Line::new(ME),
                cap: None,
                why: None,
                kept: load_json_or_default(&talk.dir, FILE),
                can: HashMap::new(),
            }),
            guest: Mutex::default(),
            open,
            finder,
            page: Mutex::default(),
            size,
            desk: Mutex::new(((1920.0, 1080.0), None)),
        });
        let weak = Arc::downgrade(&me);
        *grab(&me.page) = Some(Watched::new(
            talk,
            "edge",
            Duration::from_secs(2),
            move || {
                weak.upgrade().map_or(Value::Null, |e| {
                    e.ask_all();
                    e.show()
                })
            },
        ));
        let weak = Arc::downgrade(&me);
        let mut states = me.state.clone();
        talk.rt.spawn(async move {
            loop {
                let Some(e) = weak.upgrade() else { return };
                let _ = tokio::task::spawn_blocking(move || e.refresh()).await;
                if states.changed().await.is_err() {
                    return;
                }
            }
        });
        me
    }

    /// Computers that this one is paired with find each other again by themselves. Only one of the
    /// two calls, so that they never call each other at the same time.
    pub fn keep_near(self: &Arc<Self>, hub: &Arc<Hub>) {
        let (weak, hub) = (Arc::downgrade(self), Arc::clone(hub));
        self.talk.rt.spawn(async move {
            loop {
                let Some(e) = weak.upgrade() else { return };
                let near = e.finder.as_ref().map(Finder::found).unwrap_or_default();
                let up = e.connected();
                drop(e);
                let my_id = hub.identity().me().id.clone();
                for mut t in hub.trust_store().list() {
                    if !t.kind.is_computer() || up.contains(&t.id) || my_id >= t.id {
                        continue;
                    }
                    if let Some(f) = near.iter().find(|f| f.id == t.id) {
                        if t.port != f.port
                            || !f.addresses.iter().all(|a| t.last_addresses.contains(a))
                        {
                            t.last_addresses = f.addresses.clone();
                            t.port = f.port;
                            hub.trust_store().add(t.clone());
                        }
                    }
                    let _ = hub.connect(&t.id).await;
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        });
    }

    fn connected(&self) -> HashSet<DeviceId> {
        self.state
            .borrow()
            .devices
            .iter()
            .filter(|d| d.link == LinkStatus::Connected)
            .map(|d| d.id.clone())
            .collect()
    }

    fn ask_all(&self) {
        for id in self.connected() {
            self.talk.tell(&id, "edge.ask", json!({}));
        }
    }

    /// Follows who is there, and hears the mouse only when it could go somewhere.
    fn refresh(self: &Arc<Self>) {
        let all: HashSet<DeviceId> = self
            .state
            .borrow()
            .devices
            .iter()
            .map(|d| d.id.clone())
            .collect();
        let there = self.connected();
        let mut l = grab(&self.lead);
        l.can.retain(|id, _| there.contains(id));
        for id in &there {
            if l.kept.order.contains(id) && !l.can.contains_key(id) {
                l.can.insert(id.clone(), false);
                self.talk.tell(id, "edge.ask", json!({}));
            }
        }
        let before = l.kept.order.len();
        l.kept.order.retain(|o| o == ME || all.contains(o));
        if l.kept.order.len() != before {
            let _ = write_json_atomic(&self.talk.dir, FILE, &l.kept);
        }
        let up: HashSet<String> = l.can.iter().filter(|c| *c.1).map(|c| c.0.clone()).collect();
        let order = l.kept.order.clone();
        let todo = l.line.set(order, up);
        self.act(&mut l, todo);
        let wanted = l.kept.order.len() > 1;
        if wanted && l.cap.is_none() {
            let (tx, rx) = mpsc::channel();
            match (self.open)(tx) {
                Ok(c) => {
                    l.cap = Some(c);
                    l.why = None;
                    let weak = Arc::downgrade(self);
                    std::thread::spawn(move || follow(&weak, &rx));
                }
                Err(why) => l.why = Some(why.to_owned()),
            }
        } else if !wanted {
            l.cap = None;
            l.why = None;
        }
    }

    fn act(&self, l: &mut Lead, todo: Vec<Do>) {
        for d in todo {
            match d {
                Do::Grab(on) => {
                    if let Some(c) = &mut l.cap {
                        c.grab(on);
                    }
                    self.poke();
                }
                Do::Enter { to, side, at } => {
                    self.talk
                        .tell(&to, "edge.enter", json!({ "side": side, "at": at }));
                }
                Do::Leave { to } => self.talk.tell(&to, "edge.leave", json!({})),
                Do::Back { side, at } => {
                    let x = if side == Side::Left { 0.004 } else { 0.996 };
                    grab(&self.sink).move_to(x, f64::from(at));
                }
                Do::Send { to, got } => self.talk.tell(&to, "edge.do", message(&got)),
            }
        }
    }

    fn poke(&self) {
        if let Some(p) = &*grab(&self.page) {
            p.poke();
        }
    }

    fn show(&self) -> Value {
        let s = self.state.borrow().clone();
        let near: Vec<FoundDevice> = self
            .finder
            .as_ref()
            .map(Finder::found)
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f.id != s.me.id && !s.devices.iter().any(|d| d.id == f.id))
            .collect();
        let l = grab(&self.lead);
        json!({
            "order": l.kept.order,
            "can": l.can,
            "near": near,
            "at": l.line.at(),
            "why": l.why,
            "allow": l.kept.allow,
        })
    }

    /// Whether this computer can be led by another one.
    fn can_be_led(&self) -> bool {
        let ready = self
            .state
            .borrow()
            .setup
            .iter()
            .all(|s| s.id != "input" || s.state == SetupState::Ok);
        ready && grab(&self.lead).kept.allow
    }

    fn is_computer(&self, id: &str) -> bool {
        self.state
            .borrow()
            .devices
            .iter()
            .any(|d| d.id == id && d.kind.is_computer())
    }

    /// How large the desktop is, as far as it is known, and looks again for the next time.
    fn desk(self: &Arc<Self>) -> (f64, f64) {
        let mut g = grab(&self.desk);
        if g.1.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            g.1 = Some(Instant::now());
            let me = Arc::clone(self);
            self.talk.rt.spawn_blocking(move || {
                let size = (me.size)();
                grab(&me.desk).0 = size;
            });
        }
        g.0
    }

    fn guest_leaves(&self, who: &str) {
        let mut g = grab(&self.guest);
        if g.as_ref().is_some_and(|(id, _)| id == who) {
            *g = None;
            grab(&self.sink).release_all();
        }
    }

    /// Something that another computer does here.
    fn done_here(&self, from: &Who, v: &JsonMap) {
        let mut g = grab(&self.guest);
        let Some((_, guest)) = g.as_mut().filter(|(id, _)| id == from) else {
            return;
        };
        let mut sink = grab(&self.sink);
        let down = flag(v, "d");
        if let Some((dx, dy)) = pair(v, "m") {
            let out = guest.move_by(dx, dy, Instant::now());
            sink.move_to(guest.at.0, guest.at.1);
            if let Some((side, at)) = out {
                self.talk
                    .tell(from, "edge.out", json!({ "side": side, "at": at }));
            }
        } else if let Some((dx, dy)) = pair(v, "w") {
            sink.scroll(dx, dy);
        } else if let Some(b) = v
            .get("b")
            .and_then(|b| serde_json::from_value(b.clone()).ok())
        {
            sink.button(b, down);
        } else if let Some(k) = number(v, "k") {
            sink.key(k as u16, down);
        }
    }
}

/// Passes on what the mouse and keyboard do, until they are not heard any more.
fn follow(edge: &Weak<Edge>, rx: &mpsc::Receiver<Got>) {
    while let Ok(first) = rx.recv() {
        let Some(e) = edge.upgrade() else { return };
        let mut all = vec![first];
        while let Ok(g) = rx.try_recv() {
            all.push(g);
        }
        let mut l = grab(&e.lead);
        for g in together(all) {
            let todo = l.line.feed(g, Instant::now());
            e.act(&mut l, todo);
        }
    }
}

fn side_of(v: &JsonMap) -> Option<(Side, f32)> {
    let side = serde_json::from_value(v.get("side")?.clone()).ok()?;
    Some((side, number(v, "at").unwrap_or(0.5) as f32))
}

pub struct EdgeFeature(pub Arc<Edge>);

impl Feature for EdgeFeature {
    fn topic(&self) -> &'static str {
        "edge"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let e = &self.0;
        let here = from.is_empty();
        match topic {
            "edge" if here => {
                let page = grab(&e.page).clone();
                if let Some(p) = page {
                    p.on(from, &v);
                }
            }
            "edge.set" if here => {
                let mut order: Vec<String> = v
                    .get("order")
                    .and_then(|o| serde_json::from_value(o.clone()).ok())
                    .unwrap_or_default();
                let mut seen = HashSet::new();
                order.retain(|o| seen.insert(o.clone()));
                if !seen.contains(ME) {
                    order.insert(0, ME.to_owned());
                }
                {
                    let mut l = grab(&e.lead);
                    l.kept.order = order;
                    let _ = write_json_atomic(&e.talk.dir, FILE, &l.kept);
                }
                self.again();
            }
            "edge.allow" if here => {
                {
                    let mut l = grab(&e.lead);
                    l.kept.allow = flag(&v, "on");
                    let _ = write_json_atomic(&e.talk.dir, FILE, &l.kept);
                }
                let can = e.can_be_led();
                for id in e.connected().iter().filter(|id| e.is_computer(id)) {
                    e.talk.tell(id, "edge.can", json!({ "can": can }));
                }
                let guest = grab(&e.guest).as_ref().map(|g| g.0.clone());
                if let Some(id) = guest.filter(|_| !can) {
                    e.guest_leaves(&id);
                }
                e.poke();
            }
            _ if here => {}
            "edge.ask" => {
                e.desk();
                let can = e.is_computer(from) && e.can_be_led();
                e.talk.tell(from, "edge.can", json!({ "can": can }));
            }
            "edge.can" => {
                let new = {
                    let mut l = grab(&e.lead);
                    l.can.insert(from.clone(), flag(&v, "can")) != Some(flag(&v, "can"))
                };
                if new {
                    self.again();
                }
            }
            "edge.enter" => {
                let side = side_of(&v).filter(|_| e.is_computer(from) && e.can_be_led());
                if let Some((side, at)) = side {
                    let size = e.desk();
                    let new = Visitor::enter(size, side, at);
                    let place = new.at;
                    *grab(&e.guest) = Some((from.clone(), new));
                    grab(&e.sink).move_to(place.0, place.1);
                } else {
                    e.talk.tell(from, "edge.can", json!({ "can": false }));
                }
            }
            "edge.do" => e.done_here(from, &v),
            "edge.leave" => e.guest_leaves(from),
            "edge.out" => {
                if let Some((side, at)) = side_of(&v) {
                    let mut l = grab(&e.lead);
                    let todo = l.line.out(from, side, at);
                    e.act(&mut l, todo);
                }
            }
            _ => log::debug!("edge: {}", text(&v, "q")),
        }
    }

    fn on_gone(&self, who: &Who) {
        if who.is_empty() {
            let page = grab(&self.0.page).clone();
            if let Some(p) = page {
                p.gone(who);
            }
            return;
        }
        self.0.guest_leaves(who);
        {
            let mut l = grab(&self.0.lead);
            l.can.remove(who);
        }
        self.again();
    }
}

impl EdgeFeature {
    fn again(&self) {
        let e = Arc::clone(&self.0);
        self.0.talk.rt.spawn_blocking(move || {
            e.refresh();
            e.poke();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_in_a_row_become_one_but_keys_keep_their_place() {
        let m = |dx: f32| Got::Move {
            dx,
            dy: 1.0,
            out: None,
        };
        let k = Got::Key {
            code: 4,
            down: true,
            text: Some("a".to_owned()),
        };
        let got = together(vec![m(1.0), m(2.0), k.clone(), m(3.0)]);
        assert_eq!(got.len(), 3);
        assert_eq!(
            got[0],
            Got::Move {
                dx: 3.0,
                dy: 2.0,
                out: None
            }
        );
        assert_eq!(got[1], k);
    }
}

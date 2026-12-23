//! The video wall and sharing to a class.
//!
//! A phone with the wall page open sends `wall.join`. `wall.scan` lets all of them show their mark,
//! `wall.photo` takes the photo and lines them up. `wall.show {on}` fills all of them with their
//! part. `wall` tells everybody how it looks.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde_json::{json, Map, Value};

use yfph_core::message::Command;
use yfph_core::model::{DeviceId, FailureCode, JsonMap, RoleId};

use super::watch::Watched;
use super::{failed, files, flag, in_background, number, text, Feature, Run, Talk, Who};
use crate::media::frame::Frame;
use crate::media::framing::rotate_i420;
use crate::media::host::MediaHost;
use crate::media::screen::shared::{smaller, View, Wish};
use crate::media::screen::{self, ScreenSource};
use crate::wall::class::{pace, Class, MOST_VIEWERS};
use crate::wall::{arrange, find, in_a_row, Layout, Page, Photo};

struct Member {
    name: String,
    page: Page,
    code: u8,
}

#[derive(Default)]
struct State {
    members: BTreeMap<Who, Member>,
    /// From the last photo.
    layout: Option<Layout>,
    source: ScreenSource,
    /// Who takes the photo right now.
    scanning: Option<Who>,
    /// The devices are full of their part. Otherwise they show the page with the buttons.
    showing: bool,
}

impl State {
    /// How everything stands: as in the photo, or in a row while somebody is not on it.
    fn now(&self) -> Layout {
        if let Some(l) = &self.layout {
            if self
                .members
                .keys()
                .all(|id| l.tiles.iter().any(|t| t.id == *id))
            {
                return l.clone();
            }
        }
        let pages: Vec<_> = self
            .members
            .iter()
            .map(|(id, m)| (id.clone(), m.page))
            .collect();
        in_a_row(&pages)
    }
}

pub struct Wall {
    talk: Talk,
    run: Run,
    state: Arc<Mutex<State>>,
    told: Arc<Watched>,
}

fn page(v: &JsonMap) -> Option<Page> {
    let mark = v.get("mark")?.as_object()?;
    let p = Page {
        w: number(v, "w")?,
        h: number(v, "h")?,
        mark: (
            number(mark, "x")?,
            number(mark, "y")?,
            number(mark, "w")?,
            number(mark, "h")?,
        ),
    };
    let ok = p.w > 1.0 && p.h > 1.0 && p.mark.2 > 1.0 && p.mark.3 > 1.0;
    ok.then_some(p)
}

/// The photo in grey, upright, and not larger than needed.
fn grey(path: &std::path::Path) -> Option<Photo> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let turn = dec.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    if let Some(t) = turn {
        img.apply_orientation(t);
    }
    if img.width().max(img.height()) > 2_000 {
        img = img.thumbnail(2_000, 2_000);
    }
    let l = img.into_luma8();
    Some(Photo {
        width: l.width() as usize,
        height: l.height() as usize,
        luma: l.into_raw(),
    })
}

impl Wall {
    pub fn new(talk: &Talk, run: Run) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let look = Arc::clone(&state);
        let told = Watched::new(talk, "wall", Duration::from_secs(60), move || {
            let g = look.lock().unwrap_or_else(|e| e.into_inner());
            let l = g.now();
            let tiles: Vec<Value> = l
                .tiles
                .iter()
                .map(|t| {
                    let mut v = serde_json::to_value(t).unwrap_or_default();
                    v["name"] = json!(g.members.get(&t.id).map(|m| m.name.as_str()));
                    v
                })
                .filter(|v| !v["name"].is_null())
                .collect();
            json!({
                "ratio": l.ratio,
                "tiles": tiles,
                "source": g.source,
                "lined_up": g.layout.is_some(),
                "scanning": g.scanning.is_some(),
                "showing": g.showing,
            })
        });
        Self {
            talk: talk.clone(),
            run,
            state,
            told,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Gives every device its part of the picture.
    fn deal(run: &Run, state: &Mutex<State>) {
        let (layout, source) = {
            let g = state.lock().unwrap_or_else(|e| e.into_inner());
            (g.now(), g.source.clone())
        };
        let (w, h) = screen::size_of(&source).unwrap_or((16, 9));
        let picture = f64::from(w) / f64::from(h.max(1));
        for t in &layout.tiles {
            let cut = t.part(layout.ratio, picture);
            let settings = json!({ "show": true, "source": source, "part": cut });
            let Value::Object(settings) = settings else {
                continue;
            };
            run(Command::ChangeRole {
                phone_id: DeviceId::from(t.id.as_str()),
                role: RoleId::Wall,
                settings,
            });
        }
    }

    fn deal_soon(&self) {
        self.told.poke();
        let (run, state) = (Arc::clone(&self.run), Arc::clone(&self.state));
        // Asking the system for its windows can take a moment.
        self.talk
            .rt
            .spawn_blocking(move || Self::deal(&run, &state));
    }

    /// Tells everybody but the photographer to show their mark, or to stop that.
    fn marks(&self, by: Option<&Who>) {
        let who: Vec<(Who, u8)> = {
            let mut g = self.lock();
            g.scanning = by.cloned();
            g.members.iter().map(|(w, m)| (w.clone(), m.code)).collect()
        };
        for (w, code) in who {
            let shown = by.is_some_and(|b| *b != w);
            let cells = shown.then(|| crate::wall::cells(code).to_vec());
            self.talk.tell(
                &w,
                "wall.mark",
                json!({ "cells": cells, "across": crate::wall::CELLS }),
            );
        }
        self.told.poke();
    }
}

impl Feature for Wall {
    fn topic(&self) -> &'static str {
        "wall"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        match topic {
            "wall" => self.told.on(from, &v),
            "wall.join" => {
                let Some(page) = page(&v) else { return };
                let by = {
                    let mut g = self.lock();
                    let known = |l: &Layout| l.tiles.iter().any(|t| t.id == *from);
                    if g.showing && g.layout.as_ref().is_some_and(|l| !known(l)) {
                        // The one that took the photo looks on. It would spoil the picture.
                        return;
                    }
                    let taken: Vec<u8> = g.members.values().map(|m| m.code).collect();
                    let free = (1..32).find(|c| !taken.contains(c)).unwrap_or(31);
                    let code = g.members.get(from).map_or(free, |m| m.code);
                    let turned = g.members.get(from).is_some_and(|m| m.page != page);
                    let name = text(&v, "name").to_owned();
                    g.members.insert(from.clone(), Member { name, page, code });
                    if turned && g.scanning.is_none() {
                        // It stands another way now, so the photo is no longer true.
                        g.layout = None;
                    }
                    g.scanning.clone()
                };
                if by.is_some() {
                    self.marks(by.as_ref());
                } else {
                    self.deal_soon();
                }
            }
            "wall.leave" => self.on_gone(from),
            "wall.show" => {
                let mut g = self.lock();
                g.showing = flag(&v, "on") && !g.members.is_empty();
                drop(g);
                self.deal_soon();
            }
            "wall.source" => {
                let s = v.get("source").cloned().unwrap_or_default();
                if let Ok(s) = serde_json::from_value(s) {
                    self.lock().source = s;
                    self.deal_soon();
                }
            }
            "wall.scan" => {
                let others = {
                    let g = self.lock();
                    g.members.keys().filter(|w| *w != from).count()
                };
                let on = flag(&v, "on");
                if on && others == 0 {
                    let why = "Open \"Wall and frame\" on the other devices first.";
                    self.talk
                        .answer(from, topic, &v, Err(failed(FailureCode::NotFound, why)));
                    return;
                }
                self.marks(on.then_some(from));
                self.talk
                    .answer(from, topic, &v, Ok(json!({ "others": others })));
            }
            "wall.photo" => {
                let (talk, state) = (self.talk.clone(), Arc::clone(&self.state));
                let (run, told) = (Arc::clone(&self.run), Arc::clone(&self.told));
                let by = from.clone();
                in_background(&self.talk, from, topic, v, move |v| {
                    let dir = talk.dir.join("wall");
                    let at = files::take(&talk, text(v, "file"), &dir, "photo.jpg")?;
                    let photo = grey(&at);
                    let _ = std::fs::remove_file(&at);
                    let photo = photo.ok_or_else(|| {
                        failed(FailureCode::NotSupported, "That photo could not be read.")
                    })?;
                    let found = find(&photo);
                    let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
                    let mut seen = Vec::new();
                    let mut missing = Vec::new();
                    for (id, m) in g.members.iter().filter(|(id, _)| **id != by) {
                        match found.iter().find(|f| f.code == m.code) {
                            Some(f) => seen.push((id.clone(), m.page, f.clone())),
                            None => missing.push(m.name.clone()),
                        }
                    }
                    if seen.is_empty() {
                        let why = "No screen was found. Go closer, and switch the flash off.";
                        return Err(failed(FailureCode::NotFound, why));
                    }
                    if missing.is_empty() {
                        g.layout = arrange(&seen);
                        // The one that took the photo is not part of the wall.
                        g.members.remove(&by);
                        g.showing = true;
                    }
                    drop(g);
                    if missing.is_empty() {
                        Self::deal(&run, &state);
                    }
                    told.poke();
                    Ok(json!({ "found": seen.len(), "missing": missing }))
                });
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        self.told.gone(who);
        let (left, stop) = {
            let mut g = self.lock();
            let stop = g.scanning.as_ref() == Some(who);
            let left = g.members.remove(who).is_some();
            g.showing &= !g.members.is_empty();
            (left, stop)
        };
        if stop {
            self.marks(None);
        }
        if left {
            self.deal_soon();
        }
    }
}

/// Which picture a class sees.
#[derive(Clone, PartialEq)]
enum Shown {
    Screen(ScreenSource),
    /// The screen of a phone that is sent here.
    Phone(DeviceId),
}

struct Lesson {
    class: Class,
    shown: Shown,
    source: Value,
    view: Option<View>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Lesson {
    fn drop(&mut self) {
        if let Some(t) = &self.task {
            t.abort();
        }
    }
}

/// `class.start {source}`, `class.stop`, and `class` for how it stands.
pub struct ClassShare {
    talk: Talk,
    host: Weak<MediaHost>,
    on: Arc<Mutex<Option<Lesson>>>,
    told: Arc<Watched>,
}

fn wish(viewers: usize) -> Wish {
    Wish {
        fps: pace(viewers),
        most: 1_280,
        part: None,
    }
}

fn lesson_state(l: Option<&Lesson>) -> Value {
    let Some(l) = l else {
        return json!({ "on": false });
    };
    let urls: Vec<String> = yfph_core::offer::local_addrs()
        .into_iter()
        .filter(std::net::IpAddr::is_ipv4)
        .map(|ip| format!("http://{ip}:{}/?k={}", l.class.port, l.class.key))
        .collect();
    json!({
        "on": true,
        "url": urls.first(),
        "urls": urls,
        "viewers": l.class.viewers(),
        "most": MOST_VIEWERS,
        "source": l.source,
    })
}

impl ClassShare {
    pub fn new(talk: &Talk, host: &Arc<MediaHost>) -> Self {
        let on: Arc<Mutex<Option<Lesson>>> = Arc::default();
        let look = Arc::clone(&on);
        let told = Watched::new(talk, "class", Duration::from_secs(20), move || {
            lesson_state(look.lock().unwrap_or_else(|e| e.into_inner()).as_ref())
        });
        Self {
            talk: talk.clone(),
            host: Arc::downgrade(host),
            on,
            told,
        }
    }

    fn start(&self, from: &Who, topic: &str, v: JsonMap) {
        let source = v.get("source").cloned().unwrap_or(Value::Null);
        let shown = match (source["kind"].as_str(), source["id"].as_str()) {
            (Some("phone"), Some(id)) => Shown::Phone(DeviceId::from(id)),
            _ => Shown::Screen(serde_json::from_value(source.clone()).unwrap_or_default()),
        };
        let (host, on, told) = (
            self.host.clone(),
            Arc::clone(&self.on),
            Arc::clone(&self.told),
        );
        let (talk, from, topic) = (self.talk.clone(), from.clone(), topic.to_owned());
        self.talk.rt.spawn(async move {
            let lock = || on.lock().unwrap_or_else(|e| e.into_inner());
            let running = lock().is_some();
            if !running {
                let (on2, told2) = (Arc::downgrade(&on), Arc::downgrade(&told));
                let changed = move |n: usize| {
                    if let Some(on) = on2.upgrade() {
                        let g = on.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(v) = g.as_ref().and_then(|l| l.view.as_ref()) {
                            v.set(wish(n));
                        }
                    }
                    if let Some(t) = told2.upgrade() {
                        t.poke();
                    }
                };
                match Class::open(changed).await {
                    Ok(class) => {
                        *lock() = Some(Lesson {
                            class,
                            shown: shown.clone(),
                            source: Value::Null,
                            view: None,
                            task: None,
                        });
                    }
                    Err(e) => {
                        let why = format!("The page for the class could not be opened: {e}");
                        let f = failed(FailureCode::NotSupported, why);
                        talk.answer(&from, &topic, &v, Err(f));
                        return;
                    }
                }
            }
            let state = {
                let mut g = lock();
                if let (Some(l), Some(h)) = (g.as_mut(), host.upgrade()) {
                    l.source = source;
                    l.shown = shown.clone();
                    let to = l.class.sink();
                    if let Some(t) = l.task.take() {
                        t.abort();
                    }
                    l.view = None;
                    match shown {
                        Shown::Screen(s) => {
                            let n = l.class.viewers();
                            l.view = Some(h.watch_screen(&s, wish(n), to));
                        }
                        Shown::Phone(id) => l.task = Some(tokio::spawn(phone(host, id, to))),
                    }
                }
                lesson_state(g.as_ref())
            };
            talk.answer(&from, &topic, &v, Ok(state));
            told.poke();
        });
    }
}

/// Follows a phone's screen, also when it goes away and comes back.
async fn phone(host: Weak<MediaHost>, id: DeviceId, to: impl Fn(Arc<Frame>) + Send) {
    loop {
        let rx = host.upgrade().and_then(|h| h.phone_screen(&id));
        if let Some(mut rx) = rx {
            while rx.changed().await.is_ok() {
                let shot = rx.borrow_and_update().clone();
                if let Some(s) = shot {
                    let upright = tokio::task::spawn_blocking(move || {
                        let f = smaller(&s.frame, 1_280, None);
                        match s.rotation {
                            0 => f,
                            by => rotate_i420(&f, by),
                        }
                    });
                    if let Ok(f) = upright.await {
                        to(Arc::new(f));
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

impl Feature for ClassShare {
    fn topic(&self) -> &'static str {
        "class"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        match topic {
            "class" => self.told.on(from, &v),
            "class.start" => self.start(from, topic, v),
            "class.stop" => {
                let old = self.on.lock().unwrap_or_else(|e| e.into_inner()).take();
                drop(old);
                self.told.poke();
                self.talk
                    .answer(from, topic, &v, Ok(Value::Object(Map::new())));
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        self.told.gone(who);
    }
}

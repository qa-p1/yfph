//! An avatar in place of the person: the phone sends its camera as the stream `avatar`, this
//! computer follows the face, the hands and the body, and draws somebody else who moves like that.
//!
//! The settings of the role `avatar`: `model` (`fox`, `robot`, `me` or `file:` and a name), `face`,
//! `hands`, `body`, and `send_as` (`webcam`, `vtuber` or `both`).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use base64::Engine;
use serde_json::{json, Value};
use tokio::sync::watch;

use yfph_core::model::{AppFailure, DeviceId, FailureCode, JsonMap, RoleId, RoleRun};

use super::watch::Watched;
use super::{failed, files, in_background, text, Feature, Talk, Who};
use crate::avatar::eyes::{Eyes, Parts};
use crate::avatar::rig::Pose;
use crate::avatar::stage::Stage;
use crate::avatar::toon::{self, Toon};
use crate::avatar::{vmc, vrm};
use crate::media::frame::{Frame, Shot};
use crate::media::framing::{fit_i420, rotate_i420, Size};
use crate::media::host::MediaHost;
use crate::media::screen::shared::smaller;

const SIZE: (u32, u32) = (1_280, 720);
const EVERY: Duration = Duration::from_millis(33);
/// Without anybody in the picture for this long, the avatar rests.
const ALONE: Duration = Duration::from_millis(700);

/// What a phone wants to be.
#[derive(Debug, Clone, PartialEq)]
struct Wish {
    model: String,
    parts: Parts,
    data: bool,
}

impl Wish {
    fn of(s: &JsonMap) -> Self {
        let on = |k: &str, or: bool| s.get(k).and_then(Value::as_bool).unwrap_or(or);
        let to = text(s, "send_as");
        Self {
            model: Some(text(s, "model"))
                .filter(|m| !m.is_empty())
                .unwrap_or("fox")
                .to_owned(),
            parts: Parts {
                face: on("face", true),
                hands: on("hands", true),
                body: on("body", false),
            },
            data: to != "webcam",
        }
    }
}

/// What is known about one phone, for its page.
#[derive(Debug, Clone, Default, PartialEq)]
struct Now {
    /// Somebody is in the picture.
    here: bool,
    face: bool,
    hands: bool,
    body: bool,
    why: Option<String>,
}

#[derive(Default)]
struct Inner {
    now: HashMap<DeviceId, Now>,
}

struct Shared {
    talk: Talk,
    page: Arc<Watched>,
    host: Weak<MediaHost>,
    inner: Mutex<Inner>,
}

pub struct Avatars(Arc<Shared>);

/// What the eyes found last, for the hand that draws.
#[derive(Default)]
struct Found {
    pose: Pose,
    at: Option<Instant>,
}

fn grab<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Avatars {
    pub fn new(talk: &Talk, host: &Arc<MediaHost>) -> Self {
        let me = Arc::new_cyclic(|weak: &Weak<Shared>| {
            let w = weak.clone();
            let page = Watched::new(talk, "avatar", Duration::from_secs(5), move || {
                w.upgrade().map_or(Value::Null, |m| m.show())
            });
            Shared {
                talk: talk.clone(),
                page,
                host: Arc::downgrade(host),
                inner: Mutex::default(),
            }
        });
        let weak = Arc::downgrade(&me);
        let named = std::thread::Builder::new().name("avatars".to_owned());
        if let Err(e) = named.spawn(move || keep(&weak)) {
            log::warn!("no thread for avatars: {e}");
        }
        Self(me)
    }
}

impl Shared {
    fn dir(&self) -> PathBuf {
        self.talk.dir.join("avatars")
    }

    /// The avatars that somebody brought, by the names of their files.
    fn own(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.dir())
            .into_iter()
            .flatten()
            .flatten();
        let mut names: Vec<String> = all
            .filter_map(|f| {
                let n = f.file_name().to_string_lossy().into_owned();
                n.strip_suffix(".vrm").map(str::to_owned)
            })
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    fn show(&self) -> Value {
        let now: serde_json::Map<String, Value> = grab(&self.inner)
            .now
            .iter()
            .map(|(id, n)| {
                let v = json!({
                    "here": n.here, "face": n.face, "hands": n.hands, "body": n.body, "why": n.why,
                });
                (id.as_str().to_owned(), v)
            })
            .collect();
        json!({ "own": self.own(), "now": now, "port": vmc::PORT })
    }

    fn change(&self, id: &DeviceId, f: impl FnOnce(&mut Now)) {
        let changed = {
            let mut g = grab(&self.inner);
            let n = g.now.entry(id.clone()).or_default();
            let old = n.clone();
            f(n);
            *n != old
        };
        if changed {
            self.page.poke();
        }
    }

    /// Everybody who wears an avatar right now.
    fn wearing(&self) -> Vec<(DeviceId, Wish)> {
        let Some(h) = self.host.upgrade() else {
            return Vec::new();
        };
        h.wanted(RoleId::Avatar)
            .into_iter()
            .filter(|(_, s)| s.run == RoleRun::On)
            .map(|(id, s)| (id, Wish::of(&s.settings)))
            .collect()
    }

    /// The wish of one phone. Only the first one sends data, because apps expect one person.
    fn wish(&self, id: &DeviceId) -> Option<Wish> {
        let all = self.wearing();
        let first = all.iter().find(|(_, w)| w.data).map(|(i, _)| i.clone());
        let (_, mut w) = all.into_iter().find(|(i, _)| i == id)?;
        w.data &= first.as_ref() == Some(id);
        Some(w)
    }

    fn import(&self, v: &JsonMap) -> Result<Value, AppFailure> {
        let dir = self.dir();
        let at = files::take(&self.talk, text(v, "upload"), &dir, "new.part")?;
        let no = |why: String| {
            let _ = std::fs::remove_file(&at);
            failed(FailureCode::Refused, why)
        };
        let raw = std::fs::read(&at).map_err(|_| AppFailure::of(FailureCode::NotFound))?;
        // Reading all of it now says at once if it does not work.
        let model = vrm::load(&raw).map_err(no)?;
        let file = text(v, "name");
        let file = file.rsplit_once('.').map_or(file, |f| f.0);
        let name = Some(model.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(file);
        let name = files::safe_name(name).replace('.', " ");
        let to = dir.join(format!("{}.vrm", name.trim()));
        std::fs::rename(&at, &to).map_err(|e| no(format!("Not saved: {e}")))?;
        if let Some(jpg) = portrait(model) {
            let _ = std::fs::write(to.with_extension("jpg"), jpg);
        }
        self.page.poke();
        Ok(json!({ "name": name.trim() }))
    }

    /// How one of them looks at rest.
    fn picture(&self, v: &JsonMap) -> Result<Value, AppFailure> {
        let name = text(v, "name");
        let known = self.own().iter().any(|n| n == name);
        let jpg = known
            .then(|| std::fs::read(self.dir().join(format!("{name}.jpg"))).ok())
            .flatten()
            .ok_or_else(|| AppFailure::of(FailureCode::NotFound))?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(jpg);
        Ok(json!({ "b64": b64 }))
    }

    fn remove(&self, v: &JsonMap) -> Result<Value, AppFailure> {
        let name = text(v, "name");
        if !self.own().iter().any(|n| n == name) {
            return Err(AppFailure::of(FailureCode::NotFound));
        }
        std::fs::remove_file(self.dir().join(format!("{name}.vrm")))
            .map_err(|e| failed(FailureCode::NotFound, format!("Not removed: {e}")))?;
        let _ = std::fs::remove_file(self.dir().join(format!("{name}.jpg")));
        self.page.poke();
        Ok(json!({}))
    }
}

/// A picture of an avatar for the page of the phone.
fn portrait(m: vrm::Model) -> Option<Vec<u8>> {
    let (w, h) = (700, 760);
    let back = toon::stage(w, h, false)?;
    let c = Stage::new(m).draw(&Pose::default(), w as usize, h as usize);
    let rgb: Vec<u8> = (0..c.dots.len())
        .flat_map(|i| over(&c.dots, back.data(), i))
        .collect();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(out)
}

/// One point of an avatar in front of its stage.
fn over(dots: &[[u8; 4]], back: &[u8], i: usize) -> [u8; 3] {
    let (d, left) = (dots[i], 255 - u32::from(dots[i][3]));
    std::array::from_fn(|k| {
        let b = u32::from(back[i * 4 + k]) * left / 255;
        (u32::from(d[k]) + b).min(255) as u8
    })
}

/// Starts the drawing for every phone that wears an avatar.
fn keep(me: &Weak<Shared>) {
    let busy: Arc<Mutex<HashSet<DeviceId>>> = Arc::default();
    loop {
        {
            let Some(me) = me.upgrade() else { return };
            for (id, _) in me.wearing() {
                if !grab(&busy).insert(id.clone()) {
                    continue;
                }
                let (weak, busy, id2) = (Arc::downgrade(&me), Arc::clone(&busy), id.clone());
                let named = std::thread::Builder::new().name("avatar".to_owned());
                let run = named.spawn(move || {
                    wear(&weak, &id2);
                    if let Some(me) = weak.upgrade() {
                        grab(&me.inner).now.remove(&id2);
                        me.page.poke();
                    }
                    grab(&busy).remove(&id2);
                });
                if let Err(e) = run {
                    log::warn!("no thread for an avatar: {e}");
                }
            }
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

/// The newest picture, if there is one that was not seen yet.
fn next(
    me: &Shared,
    id: &DeviceId,
    from: &mut Option<watch::Receiver<Option<Shot>>>,
) -> Option<Shot> {
    // A stream that opened again is a new one.
    if from.as_ref().is_none_or(|r| r.has_changed().is_err()) {
        *from = me.host.upgrade()?.behind(id);
    }
    let r = from.as_mut()?;
    if r.has_changed().unwrap_or(false) {
        r.borrow_and_update().clone()
    } else {
        None
    }
}

/// Follows the person until the role ends.
fn look(me: &Weak<Shared>, id: &DeviceId, found: &Mutex<Found>) {
    let mut eyes: Option<Eyes> = None;
    let mut from = None;
    loop {
        let Some(me) = me.upgrade() else { return };
        let Some(w) = me.wish(id) else { return };
        if w.parts == Parts::default() || (w.model == "me" && !w.data) {
            // Nothing to follow.
            drop(me);
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        let Some(shot) = next(&me, id, &mut from) else {
            drop(me);
            std::thread::sleep(Duration::from_millis(4));
            continue;
        };
        let Some(models) = me.host.upgrade().map(|h| h.models()) else {
            return;
        };
        let small = smaller(&shot.frame, 640, None);
        let f = match shot.rotation {
            0 => small,
            by => rotate_i420(&small, by),
        };
        let eyes = eyes.get_or_insert_with(|| Eyes::new(models));
        match eyes.see(&f, w.parts) {
            Ok(Some(pose)) => {
                let mut g = grab(found);
                (g.pose, g.at) = (pose, Some(Instant::now()));
            }
            Ok(None) => {}
            Err(e) => {
                log::warn!("avatar: {e}");
                me.change(id, |n| {
                    n.why = Some("The part that sees a person is missing.".to_owned());
                });
                drop(me);
                std::thread::sleep(Duration::from_secs(5));
            }
        }
    }
}

/// Who is drawn.
enum Dressed {
    Toon(Toon, tiny_skia::Pixmap),
    Me,
    Own(Box<Stage>, tiny_skia::Pixmap),
}

fn dress(me: &Shared, model: &str) -> Result<Dressed, String> {
    let stage = |robot| {
        toon::stage(SIZE.0, SIZE.1, robot)
            .ok_or_else(|| "There is no room for a picture.".to_owned())
    };
    if let Some(name) = model.strip_prefix("file:") {
        if !me.own().iter().any(|n| n == name) {
            return Err("That avatar is not on this computer any more.".to_owned());
        }
        let raw = std::fs::read(me.dir().join(format!("{name}.vrm")))
            .map_err(|e| format!("That avatar cannot be read: {e}"))?;
        let own = Stage::new(vrm::load(&raw)?);
        return Ok(Dressed::Own(Box::new(own), stage(false)?));
    }
    Ok(match model {
        "me" => Dressed::Me,
        "robot" => Dressed::Toon(Toon::Robot, stage(true)?),
        _ => Dressed::Toon(Toon::Fox, stage(false)?),
    })
}

fn paint(who: &Dressed, p: &Pose, shot: Option<&Shot>) -> Option<Frame> {
    let (w, h) = SIZE;
    match who {
        Dressed::Me => {
            let s = shot?;
            Some(fit_i420(
                &s.frame,
                s.rotation,
                Size {
                    width: w,
                    height: h,
                },
                None,
            ))
        }
        Dressed::Toon(t, stage) => {
            let mut m = stage.clone();
            toon::draw(&mut m, *t, p);
            let all = m.data();
            Some(Frame::painted(w, h, |i| {
                [all[i * 4], all[i * 4 + 1], all[i * 4 + 2]]
            }))
        }
        Dressed::Own(s, stage) => {
            let c = s.draw(p, w as usize, h as usize);
            let back = stage.data();
            Some(Frame::painted(w, h, |i| over(&c.dots, back, i)))
        }
    }
}

/// Draws for one phone until its role ends.
fn wear(weak: &Weak<Shared>, id: &DeviceId) {
    let found: Arc<Mutex<Found>> = Arc::default();
    {
        let (weak, id, found) = (weak.clone(), id.clone(), Arc::clone(&found));
        let named = std::thread::Builder::new().name("avatar eyes".to_owned());
        if let Err(e) = named.spawn(move || look(&weak, &id, &found)) {
            log::warn!("no thread for an avatar: {e}");
        }
    }
    let mut who: Option<(String, Dressed)> = None;
    let mut data: Option<vmc::Sender> = None;
    let mut from = None;
    let mut shot: Option<Shot> = None;
    let mut pose = Pose::default();
    let mut last = Instant::now();
    loop {
        let begun = Instant::now();
        {
            let Some(me) = weak.upgrade() else { return };
            let Some(w) = me.wish(id) else { return };
            if who.as_ref().is_none_or(|(m, _)| *m != w.model) {
                let (new, why) = match dress(&me, &w.model) {
                    Ok(n) => (Some(n), None),
                    Err(e) => (dress(&me, "fox").ok(), Some(e)),
                };
                me.change(id, |n| n.why = why);
                who = new.map(|n| (w.model.clone(), n));
            }
            if let Some(s) = next(&me, id, &mut from) {
                shot = Some(s);
            }
            let to = {
                let g = grab(&found);
                let here = g.at.is_some_and(|t| t.elapsed() < ALONE);
                here.then(|| g.pose.clone())
            };
            me.change(id, |n| {
                n.here = to.is_some();
                let p = to.as_ref();
                n.face = p.is_some_and(|p| p.face);
                n.hands = p.is_some_and(|p| p.hands[0] || p.hands[1]);
                n.body = p.is_some_and(|p| p.body);
            });
            let mut to = to.unwrap_or_default();
            // The whole figure stays in the picture while somebody walks out of it.
            to.body = w.parts.body;
            pose.follow(&to, begun.duration_since(last).as_secs_f32().min(0.25));
            last = begun;
            if w.data {
                if data.is_none() {
                    data = vmc::Sender::new(vmc::PORT)
                        .map_err(|e| log::warn!("avatar data: {e}"))
                        .ok();
                }
                if let Some(d) = &data {
                    d.send(&pose);
                }
            }
            let host = me.host.upgrade();
            // Before the camera is there, there is nothing to show either.
            if let (Some(h), Some((_, who)), true) = (host, &who, shot.is_some()) {
                if let Some(f) = paint(who, &pose, shot.as_ref()) {
                    h.wear(id, Arc::new(f));
                }
            }
        }
        std::thread::sleep(
            EVERY
                .saturating_sub(begun.elapsed())
                .max(Duration::from_millis(3)),
        );
    }
}

impl Feature for Avatars {
    fn topic(&self) -> &'static str {
        "avatar"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let me = Arc::clone(&self.0);
        let talk = &self.0.talk;
        match topic {
            "avatar" => self.0.page.on(from, &v),
            "avatar.import" => in_background(talk, from, topic, v, move |v| me.import(v)),
            "avatar.picture" => in_background(talk, from, topic, v, move |v| me.picture(v)),
            "avatar.remove" => in_background(talk, from, topic, v, move |v| me.remove(v)),
            _ => {
                let no = Err(AppFailure::of(FailureCode::NotSupported));
                talk.answer(from, topic, &v, no);
            }
        }
    }

    fn on_gone(&self, who: &Who) {
        self.0.page.gone(who);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn an_avatar_comes_and_goes() {
        let (talk, mut events, dir) = crate::features::pads::tests::talk("avatars").await;
        let me = Shared {
            page: Watched::new(&talk, "avatar", Duration::from_secs(5), || Value::Null),
            talk: talk.clone(),
            host: Weak::new(),
            inner: Mutex::default(),
        };
        let put = |bytes: &[u8]| {
            std::fs::create_dir_all(dir.join("incoming")).unwrap();
            std::fs::write(dir.join("incoming").join("up1"), bytes).unwrap();
            json!({"upload": "up1", "name": "Mine.vrm"})
                .as_object()
                .unwrap()
                .clone()
        };
        let why = me.import(&put(b"no avatar")).unwrap_err();
        assert!(why.message.contains("VRM"), "{}", why.message);
        assert!(me.own().is_empty());
        let good = include_bytes!("../../tests/pictures/small.vrm");
        let name = me.import(&put(good)).unwrap();
        assert_eq!(name["name"], "Small");
        assert_eq!(me.own(), ["Small"]);
        let v = json!({"name": "Small"}).as_object().unwrap().clone();
        assert!(me.picture(&v).unwrap()["b64"].as_str().unwrap().len() > 1_000);
        assert!(matches!(dress(&me, "file:Small"), Ok(Dressed::Own(..))));
        let odd = json!({"name": "../Small"}).as_object().unwrap().clone();
        assert!(me.remove(&odd).is_err());
        me.remove(&v).unwrap();
        assert!(me.own().is_empty() && dress(&me, "file:Small").is_err());
        let _ = events.try_recv();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_wish_of_an_empty_role_is_the_fox() {
        let w = Wish::of(&JsonMap::new());
        assert_eq!(w.model, "fox");
        assert!(w.parts.face && w.parts.hands && !w.parts.body && w.data);
        let s = json!({"model": "file:Me", "hands": false, "body": true, "send_as": "webcam"});
        let w = Wish::of(s.as_object().unwrap());
        assert_eq!(w.model, "file:Me");
        assert!(!w.parts.hands && w.parts.body && !w.data);
    }
}

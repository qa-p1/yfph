//! Dictate: what is said to the phone is written on the computer, shown over it as captions, or
//! translated.
//!
//! The phone sends its voice while the role `dictate` is on. One thread hears it, because that takes
//! all of a few processors. The settings of the role say what happens with the words: `mode` (`type`,
//! `captions`, `translate`, `tv`), `sound` (`phone` or `pc`), `from`, `to`, `model`, `over`.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use yfph_core::message::Command;
use yfph_core::model::{AppFailure, DeviceId, FailureCode, JsonMap, RoleId, RoleRun};

use super::tv::Tvs;
use super::watch::Watched;
use super::{failed, text, Feature, Press, Run, Talk, TypeText, Who};
use crate::apps::{field, front, system};
use crate::media::host::MediaHost;
use crate::media::loopback::{system_loopback, Loopback};
use crate::media::screen;
use crate::overlay::Overlay;
use crate::speech::commands::{read, Page, Say};
use crate::speech::ear::{can_hear, Ear, Whisper};
use crate::speech::listen::{Down, Heard, Listener};
use crate::speech::models::Models;
use crate::speech::translate::{languages, needs, way, Translator};

const HEAR: [&str; 2] = ["quick", "better"];
/// Lines that the page shows.
const KEPT: usize = 40;
const REST: Duration = Duration::from_secs(90);
/// How long captions stay after the last word.
const STAY: Duration = Duration::from_secs(6);

/// What dictation does on the computer. Tests bring their own.
pub trait Desk: Send + Sync {
    /// The phone that dictates, and its settings.
    fn who(&self) -> Option<(DeviceId, JsonMap)>;
    fn write(&self, s: &str, back: u32);
    fn line(&self);
    fn open(&self, app: &str) -> Result<(), String>;
    fn knows(&self, app: &str) -> bool;
    /// False when no microphone is in use.
    fn mute(&self) -> bool;
    fn stop(&self, who: &DeviceId);
    /// The app in front, and whether its cursor takes text.
    fn front(&self) -> (Option<String>, Option<bool>);
    fn tv(&self, s: &str);
    fn sound(&self) -> Result<Box<dyn Loopback>, AppFailure>;
    fn level(&self, who: &DeviceId, rms: f32);
    fn captions(&self, old: &str, now: &str) -> Result<(), AppFailure>;
    fn ear(&self, model: PathBuf) -> Result<Box<dyn Ear>, AppFailure> {
        Whisper::open(&model).map(|w| Box::new(w) as Box<dyn Ear>)
    }
}

pub struct Computer {
    pub host: Weak<MediaHost>,
    pub write: TypeText,
    pub press: Press,
    pub run: Run,
    pub tvs: Weak<Tvs>,
    pub program: Option<PathBuf>,
    pub over: Mutex<Option<Overlay>>,
    pub apps: Mutex<Option<Vec<String>>>,
}

impl Desk for Computer {
    fn who(&self) -> Option<(DeviceId, JsonMap)> {
        let all = self.host.upgrade()?.wanted(RoleId::Dictate);
        let on = all.into_iter().find(|(_, s)| s.run == RoleRun::On);
        on.map(|(id, s)| (id, s.settings))
    }

    fn write(&self, s: &str, back: u32) {
        (self.write)(s, back);
    }

    fn line(&self) {
        // Shift with Enter: Enter alone would send a message in a chat.
        (self.press)(&[0xE1, 0x28]);
    }

    fn open(&self, app: &str) -> Result<(), String> {
        system::open_app(app)
    }

    fn knows(&self, app: &str) -> bool {
        let mut g = grab(&self.apps);
        let all = g.get_or_insert_with(|| {
            let all = system::installed();
            all.into_iter().map(|a| a.name.to_lowercase()).collect()
        });
        all.iter()
            .any(|a| a == app || a.split(' ').any(|w| w == app) || a.starts_with(app))
    }

    fn mute(&self) -> bool {
        let Some(h) = self.host.upgrade() else {
            return false;
        };
        let mics = h.wanted(RoleId::Mic);
        for (id, _) in &mics {
            let v = json!({ "muted": true });
            (self.run)(Command::ChangeRole {
                phone_id: id.as_str().to_owned(),
                role: RoleId::Mic,
                settings: v.as_object().cloned().unwrap_or_default(),
            });
        }
        !mics.is_empty()
    }

    fn stop(&self, who: &DeviceId) {
        (self.run)(Command::StopRole {
            phone_id: who.as_str().to_owned(),
            role: RoleId::Dictate,
        });
    }

    fn front(&self) -> (Option<String>, Option<bool>) {
        (
            front::current_front_app().map(|a| a.name),
            field::takes_text(),
        )
    }

    fn tv(&self, s: &str) {
        if let Some(t) = self.tvs.upgrade() {
            t.write(s);
        }
    }

    fn sound(&self) -> Result<Box<dyn Loopback>, AppFailure> {
        system_loopback(false).map_err(|e| {
            log::warn!("captions: {e}");
            failed(
                FailureCode::NotSupported,
                "The sound of the computer could not be heard.",
            )
        })
    }

    fn level(&self, who: &DeviceId, rms: f32) {
        if let Some(h) = self.host.upgrade() {
            h.tell_level(who, RoleId::Dictate, rms);
        }
    }

    fn captions(&self, old: &str, now: &str) -> Result<(), AppFailure> {
        let mut g = grab(&self.over);
        if old.is_empty() && now.is_empty() {
            // The program goes too: nobody needs it now.
            *g = None;
            return Ok(());
        }
        let no = || {
            failed(
                FailureCode::NotSupported,
                "This desktop does not let programs draw over others. The captions are here.",
            )
        };
        if g.as_mut().is_some_and(|o| o.ended().is_some()) {
            *g = None;
            return Err(no());
        }
        if g.is_none() {
            let all = screen::displays();
            let at = all.iter().find(|d| d.main).or(all.first());
            let (Some(p), Some(at)) = (&self.program, at) else {
                return Err(no());
            };
            *g = Overlay::below(p, at).ok();
        }
        let v = json!({ "old": old, "now": now });
        match g.as_mut().map(|o| o.say(&format!("words {v}"))) {
            Some(true) => Ok(()),
            _ => Err(no()),
        }
    }
}

fn grab<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, PartialEq)]
struct Line {
    n: u64,
    text: String,
    also: Option<String>,
    lang: String,
}

struct Getting {
    stop: Arc<AtomicBool>,
    why: Option<String>,
}

#[derive(Default)]
struct Inner {
    on: bool,
    since: Option<Instant>,
    speaking: bool,
    lines: VecDeque<Line>,
    now: String,
    next: u64,
    app: Option<String>,
    field: Option<bool>,
    why: Option<String>,
    /// What a command just did.
    did: Option<String>,
    /// Translations that are missing for what was heard.
    missing: Vec<String>,
    getting: HashMap<String, Getting>,
    /// What the last settings said, for the words that come after Stop.
    mode: String,
}

enum Sound {
    Phone(DeviceId, Vec<f32>),
    Pc(Vec<f32>),
}

pub struct Dictate {
    talk: Talk,
    page: Arc<Watched>,
    inner: Mutex<Inner>,
    models: Models,
    desk: Box<dyn Desk>,
    sound: Mutex<Sender<Sound>>,
    level: Mutex<(f32, Option<Instant>)>,
}

impl Dictate {
    pub fn new(talk: &Talk, desk: Box<dyn Desk>) -> Arc<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let me = Arc::new_cyclic(|weak: &Weak<Self>| {
            let w = weak.clone();
            let page = Watched::new(talk, "dictate", Duration::from_millis(500), move || {
                w.upgrade().map_or(Value::Null, |m| m.show())
            });
            Self {
                talk: talk.clone(),
                page,
                inner: Mutex::default(),
                models: Models::new(talk.dir.join("speech")),
                desk,
                sound: Mutex::new(tx),
                level: Mutex::default(),
            }
        });
        let weak = Arc::downgrade(&me);
        let t = std::thread::Builder::new().name("speech".to_owned());
        if let Err(e) = t.spawn(move || work(&weak, &rx)) {
            log::warn!("no thread for speech: {e}");
        }
        me
    }

    pub fn listen_to(self: &Arc<Self>, host: &MediaHost) {
        let weak = Arc::downgrade(self);
        host.on_dictate_sound(Arc::new(move |id, pcm| {
            if let Some(me) = weak.upgrade() {
                me.loud(id, pcm);
                let _ = grab(&me.sound).send(Sound::Phone(id.clone(), pcm.to_vec()));
            }
        }));
    }

    /// The bars on the phone, about sixteen times a second.
    fn loud(&self, who: &DeviceId, pcm: &[f32]) {
        let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len().max(1) as f32).sqrt();
        let show = {
            let mut g = grab(&self.level);
            g.0 = g.0.max(rms);
            if g.1.is_some_and(|t| t.elapsed() < Duration::from_millis(60)) {
                None
            } else {
                g.1 = Some(Instant::now());
                Some(std::mem::take(&mut g.0))
            }
        };
        if let Some(v) = show {
            self.desk.level(who, v);
        }
    }

    fn show(&self) -> Value {
        if self.page.watched() {
            let (app, field) = self.desk.front();
            let mut g = grab(&self.inner);
            (g.app, g.field) = (app, field);
        }
        let g = grab(&self.inner);
        let one = |id: &str| {
            let s = self.models.size(id);
            let get = g.getting.get(id);
            json!({
                "id": id, "mb": (s.all as f64 / 1e6).round(), "have": self.models.has(id),
                "got": if s.all == 0 { 0.0 } else { s.here as f64 / s.all as f64 },
                "getting": get.is_some_and(|x| x.why.is_none()),
                "why": get.and_then(|x| x.why.clone()),
            })
        };
        let all = languages();
        let pairs: Vec<String> = all
            .iter()
            .flat_map(|(a, to)| to.iter().flat_map(|b| needs(a, b)))
            .filter(|p| {
                self.models.size(p).here > 0 || g.getting.contains_key(p) || g.missing.contains(p)
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        json!({
            "can": can_hear(),
            "on": g.on,
            "secs": g.since.filter(|_| g.on).map(|t| t.elapsed().as_secs()),
            "speaking": g.speaking,
            "models": HEAR.map(one),
            "pairs": pairs.iter().map(|p| one(p)).collect::<Vec<_>>(),
            "missing": g.missing,
            "ways": all.iter().map(|(a, to)| json!({ "from": a, "to": to })).collect::<Vec<_>>(),
            "lines": g.lines.iter().map(|l| json!({
                "n": l.n, "text": l.text, "also": l.also, "lang": l.lang,
            })).collect::<Vec<_>>(),
            "now": g.now, "app": g.app, "field": g.field, "why": g.why, "did": g.did,
        })
    }

    fn keep_mode(&self, mode: &str) {
        let mut g = grab(&self.inner);
        if g.mode != mode {
            mode.clone_into(&mut g.mode);
        }
    }

    fn last_mode(&self) -> String {
        grab(&self.inner).mode.clone()
    }

    fn change(&self, f: impl FnOnce(&mut Inner)) {
        f(&mut grab(&self.inner));
        self.page.poke();
    }

    fn get(self: &Arc<Self>, what: &str) {
        let stop = Arc::new(AtomicBool::new(false));
        {
            let mut g = grab(&self.inner);
            if g.getting.get(what).is_some_and(|x| x.why.is_none()) {
                return;
            }
            let new = Getting {
                stop: Arc::clone(&stop),
                why: None,
            };
            g.getting.insert(what.to_owned(), new);
        }
        self.page.poke();
        let (me, what) = (Arc::clone(self), what.to_owned());
        self.talk.rt.spawn_blocking(move || {
            let got = me.models.get(&what, &stop);
            me.change(|g| match got {
                Err(f) if !stop.load(Ordering::Relaxed) => {
                    if let Some(x) = g.getting.get_mut(&what) {
                        x.why = Some(f.message);
                    }
                }
                _ => {
                    // Somebody who stopped may have started again.
                    if g.getting
                        .get(&what)
                        .is_some_and(|x| Arc::ptr_eq(&x.stop, &stop))
                    {
                        g.getting.remove(&what);
                    }
                    g.missing.retain(|m| *m != what);
                }
            });
        });
    }

    fn cancel(&self, what: &str) {
        self.change(|g| {
            if let Some(x) = g.getting.remove(what) {
                x.stop.store(true, Ordering::Relaxed);
            }
        });
    }
}

/// What the thread keeps between two pieces of sound.
#[derive(Default)]
struct Mind {
    who: Option<DeviceId>,
    ear: Option<(String, Box<dyn Ear>)>,
    listener: Listener,
    down: Down,
    page: Page,
    app: Option<String>,
    pc: Option<Arc<AtomicBool>>,
    translator: Option<(String, String, Translator)>,
    used: Option<Instant>,
    /// Since when captions are on the screen.
    over: Option<Instant>,
}

impl Dictate {
    /// The model that was chosen, or the other one when only that is here.
    fn model(&self, s: &JsonMap) -> Option<String> {
        let want = match text(s, "model") {
            "better" => "better",
            _ => "quick",
        };
        let other = HEAR.into_iter().find(|m| *m != want);
        [Some(want), other]
            .into_iter()
            .flatten()
            .find(|m| self.models.has(m))
            .map(str::to_owned)
    }

    /// Gets ready for a phone, and says what is in the way.
    fn begin(
        self: &Arc<Self>,
        m: &mut Mind,
        who: &DeviceId,
        s: &JsonMap,
    ) -> Result<(), AppFailure> {
        if m.who.as_ref() != Some(who) {
            m.listener = Listener::default();
            m.page.forget();
            m.who = Some(who.clone());
            self.change(|g| {
                g.on = true;
                g.since = Some(Instant::now());
                g.lines.clear();
                g.now.clear();
                (g.why, g.did) = (None, None);
                g.missing.clear();
            });
        }
        let model = self.model(s).ok_or_else(|| {
            failed(
                FailureCode::NeedsSetup,
                "The computer needs its speech model first.",
            )
        })?;
        if m.ear.as_ref().is_none_or(|e| e.0 != model) {
            m.ear = None;
            let path = self.models.path(&format!("speech-{model}.bin"));
            m.ear = Some((model, self.desk.ear(path)?));
        }
        m.used = Some(Instant::now());
        let pc = text(s, "sound") == "pc";
        if pc && m.pc.is_none() {
            m.pc = Some(self.hear_pc(who)?);
        } else if !pc {
            if let Some(stop) = m.pc.take() {
                stop.store(true, Ordering::Relaxed);
            }
        }
        Ok(())
    }

    fn hear_pc(self: &Arc<Self>, who: &DeviceId) -> Result<Arc<AtomicBool>, AppFailure> {
        let mut from = self.desk.sound()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (me, over, who) = (Arc::downgrade(self), Arc::clone(&stop), who.clone());
        std::thread::spawn(move || {
            let mut b = vec![0.0; 1_920];
            while !over.load(Ordering::Relaxed) && !from.ended() {
                let n = from.read_stereo_48k(&mut b);
                let Some(me) = me.upgrade() else { return };
                if n == 0 {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                let mono: Vec<f32> = b[..n]
                    .chunks_exact(2)
                    .map(|c| (c[0] + c[1]) / 2.0)
                    .collect();
                me.loud(&who, &mono);
                let _ = grab(&me.sound).send(Sound::Pc(mono));
            }
        });
        Ok(stop)
    }

    fn rest(&self, m: &mut Mind) {
        if let Some(stop) = m.pc.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if m.who.take().is_some() {
            // What was being said is not lost.
            self.change(|g| {
                g.on = false;
                g.speaking = false;
                g.now.clear();
            });
        }
        if m.over.take().is_some() {
            let _ = self.desk.captions("", "");
        }
        if m.used.is_some_and(|t| t.elapsed() > REST) {
            *m = Mind::default();
        }
    }

    fn add(&self, text: &str, also: Option<String>, lang: &str) {
        self.change(|g| {
            g.next += 1;
            g.lines.push_back(Line {
                n: g.next,
                text: text.to_owned(),
                also,
                lang: lang.to_owned(),
            });
            if g.lines.len() > KEPT {
                g.lines.pop_front();
            }
            g.now.clear();
        });
    }

    /// Puts what was heard over the screen, when that was asked for.
    fn over(&self, m: &mut Mind, s: &JsonMap, old: &str, now: &str) {
        if s.get("over") == Some(&Value::Bool(false)) {
            if m.over.take().is_some() {
                let _ = self.desk.captions("", "");
            }
            return;
        }
        m.over = Some(Instant::now());
        if let Err(f) = self.desk.captions(old, now) {
            self.change(|g| g.why = Some(f.message));
        }
    }

    fn handle(&self, m: &mut Mind, who: &DeviceId, s: &JsonMap, h: Heard) {
        let mode = text(s, "mode").to_owned();
        if !h.done {
            if mode == "captions" {
                let last = grab(&self.inner).lines.back().map(|l| l.text.clone());
                let fresh = m.over.is_some();
                let old = last.filter(|_| fresh).unwrap_or_default();
                self.over(m, s, &old, &h.words.text);
            }
            self.change(|g| g.now = h.words.text);
            return;
        }
        self.change(|g| (g.why, g.did) = (None, None));
        match mode.as_str() {
            "captions" => {
                self.over(m, s, &h.words.text, "");
                self.add(&h.words.text, None, &h.words.lang);
            }
            "translate" => {
                let also = self.translate(m, s, &h);
                let shown = also.clone().unwrap_or_else(|| h.words.text.clone());
                self.over(m, s, &shown, "");
                self.add(&h.words.text, also, &h.words.lang);
            }
            "tv" => {
                self.desk.tv(h.words.text.trim_end_matches('.'));
                self.add(&h.words.text, None, &h.words.lang);
            }
            _ => self.write(m, who, &h),
        }
    }

    fn write(&self, m: &mut Mind, who: &DeviceId, h: &Heard) {
        let (app, field) = self.desk.front();
        if app != m.app {
            // "Delete that" must not take anything away in another program.
            m.page.forget();
            m.app.clone_from(&app);
        }
        for say in read(&h.words.text, &|a| self.desk.knows(a)) {
            match say {
                Say::Write(s) => {
                    if field == Some(false) {
                        self.change(|g| {
                            g.why =
                                Some("Click into a text field on the computer first.".to_owned());
                        });
                    } else {
                        for part in m.page.write(&s) {
                            self.desk.write(&part, 0);
                        }
                    }
                    self.add(&s, None, &h.words.lang);
                }
                Say::Line | Say::Paragraph => {
                    for _ in 0..if say == Say::Line { 1 } else { 2 } {
                        self.desk.line();
                        m.page.line();
                    }
                    self.change(|g| g.did = Some("New line".to_owned()));
                }
                Say::Delete => {
                    let n = m.page.delete();
                    if n > 0 {
                        self.desk.write("", n);
                    }
                    let did = if n > 0 {
                        "Deleted"
                    } else {
                        "Nothing to delete"
                    };
                    self.change(|g| {
                        g.did = Some(did.to_owned());
                        if n > 1 {
                            take_last(&mut g.lines);
                        }
                    });
                }
                Say::Open(app) => {
                    let got = self.desk.open(&app);
                    self.change(|g| match got {
                        Ok(()) => g.did = Some(format!("Opened {app}")),
                        Err(e) => g.why = Some(e),
                    });
                }
                Say::Mute => {
                    if self.desk.mute() {
                        self.change(|g| g.did = Some("Your mic is muted".to_owned()));
                    } else {
                        self.desk.stop(who);
                    }
                }
                Say::Stop => self.desk.stop(who),
            }
        }
        self.change(|g| g.now.clear());
    }

    fn translate(&self, m: &mut Mind, s: &JsonMap, h: &Heard) -> Option<String> {
        let to = match text(s, "to") {
            "" => "en",
            t => t,
        };
        let from = h.words.lang.as_str();
        if from == to {
            return None;
        }
        let trouble = |f: AppFailure| {
            self.change(|g| g.why = Some(f.message));
            None
        };
        // The ear itself can write any language in English.
        let through = way(from, to).is_none();
        let (from, said) = if through {
            let (_, ear) = m.ear.as_mut()?;
            match ear.hear(&h.pcm, Some(from), true) {
                Ok(w) if to == "en" => return Some(w.text).filter(|t| !t.is_empty()),
                Ok(w) if way("en", to).is_some() => ("en".to_owned(), w.text),
                Ok(_) => {
                    self.change(|g| {
                        g.why = Some("There is no free translation into that language.".to_owned());
                    });
                    return None;
                }
                Err(f) => return trouble(f),
            }
        } else {
            (from.to_owned(), h.words.text.clone())
        };
        let missing: Vec<String> = needs(&from, to)
            .into_iter()
            .filter(|p| !self.models.has(p))
            .collect();
        if !missing.is_empty() {
            self.change(|g| g.missing = missing);
            return None;
        }
        let ready = matches!(&m.translator, Some((a, b, _)) if *a == from && b == to);
        if !ready {
            m.translator = None;
            match Translator::open(&self.models, &from, to) {
                Ok(t) => m.translator = Some((from, to.to_owned(), t)),
                Err(f) => return trouble(f),
            }
        }
        match m.translator.as_ref()?.2.text(&said) {
            Ok(t) => Some(t),
            Err(f) => trouble(f),
        }
    }
}

/// The last sentence is gone on the page as well.
fn take_last(lines: &mut VecDeque<Line>) {
    let Some(mut l) = lines.pop_back() else {
        return;
    };
    let mut all = crate::speech::translate::sentences(&l.text);
    all.pop();
    if !all.is_empty() {
        l.text = all.join(" ");
        lines.push_back(l);
    }
}

fn work(me: &Weak<Dictate>, rx: &Receiver<Sound>) {
    let mut m = Mind::default();
    loop {
        let first = match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(s) => Some(s),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Some(me) = me.upgrade() else { return };
        let Some((who, s)) = me.desk.who() else {
            // The last words before Stop count as well.
            if let (Some(who), Some((_, ear))) = (m.who.clone(), m.ear.as_mut()) {
                if let Ok(Some(h)) = m.listener.end(ear.as_mut(), None) {
                    let s = JsonMap::from_iter([("mode".to_owned(), json!(me.last_mode()))]);
                    me.handle(&mut m, &who, &s, h);
                }
            }
            me.rest(&mut m);
            continue;
        };
        me.keep_mode(text(&s, "mode"));
        let ready = me.begin(&mut m, &who, &s);
        let mut pcm = Vec::new();
        for sound in first.into_iter().chain(rx.try_iter()) {
            match sound {
                Sound::Phone(id, p) if id == who && m.pc.is_none() => pcm.extend(p),
                Sound::Pc(p) if m.pc.is_some() => pcm.extend(p),
                _ => {}
            }
        }
        if let Err(f) = ready {
            let why = Some(f.message);
            if grab(&me.inner).why != why {
                me.change(|g| g.why = why);
            }
            continue;
        }
        if m.over.is_some_and(|t| t.elapsed() > STAY) && !m.listener.speaking() {
            m.over = None;
            let _ = me.desk.captions("", "");
        }
        if pcm.is_empty() {
            continue;
        }
        let pcm = m.down.run(&pcm);
        let lang = Some(text(&s, "from")).filter(|l| !l.is_empty() && *l != "auto");
        let Some((_, ear)) = m.ear.as_mut() else {
            continue;
        };
        // More than a second behind: it catches up first.
        let behind = pcm.len() > crate::speech::ear::RATE;
        match m.listener.feed(&pcm, ear.as_mut(), lang, behind) {
            Ok(all) => {
                for h in all {
                    me.handle(&mut m, &who, &s, h);
                }
            }
            Err(f) => me.change(|g| g.why = Some(f.message)),
        }
        let speaking = m.listener.speaking();
        if grab(&me.inner).speaking != speaking {
            me.change(|g| g.speaking = speaking);
        }
    }
}

/// The part that listens to the page.
pub struct DictateFeature(pub Arc<Dictate>);

impl Feature for DictateFeature {
    fn topic(&self) -> &'static str {
        "dictate"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let what = text(&v, "what");
        match topic {
            "dictate" => {
                self.0.page.on(from, &v);
                return;
            }
            "dictate.get" => self.0.get(what),
            "dictate.cancel" => self.0.cancel(what),
            "dictate.remove" => {
                self.0.cancel(what);
                self.0.models.remove(what);
            }
            "dictate.clear" => self.0.change(|g| g.lines.clear()),
            _ => {
                let no = Err(AppFailure::of(FailureCode::NotSupported));
                self.0.talk.answer(from, topic, &v, no);
                return;
            }
        }
        self.0.page.poke();
        self.0.talk.answer(from, topic, &v, Ok(json!({})));
    }

    fn on_gone(&self, who: &Who) {
        self.0.page.gone(who);
    }
}

#[cfg(test)]
mod tests;

//! Automations and plugins on this computer: it looks at the world, runs what a rule says and
//! remembers what ran.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};

use yfph_core::model::{AppFailure, DeckStep, FailureCode, JsonMap, LinkStatus};

use super::deck::Own;
use super::sound::{Pad, Sounds};
use super::watch::Watched;
use super::{failed, flag, in_background, text, Feature, Press, Talk, Who};
use crate::apps::{audio, system};
use crate::auto::look::{camera_in_use, mic_in_use, Programs};
use crate::auto::{inverse, Do, Happened, Phone, Rule, Rules, Trigger, World};
use crate::deck::{DeckRunOutcome, DeckRunner};
use crate::plugins::{lua::Outside, Plugins};
use crate::session::{load_json_or_default, write_json_atomic};

const FILE: &str = "rules.json";
const LOG_FILE: &str = "rules.log.json";
const MOST_LOG: usize = 50;
const MOST_RULES: usize = 200;
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// What plugins can reach on this computer.
struct Computer {
    own: Arc<Own>,
    press: Press,
    sounds: Option<Arc<Sounds>>,
    heard: mpsc::UnboundedSender<Happened>,
}

impl Outside for Computer {
    fn http(
        &self,
        method: &str,
        url: &str,
        host: Option<&str>,
        body: &str,
        kind: &str,
    ) -> Result<String, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(8)))
            // An answer must not send it somewhere that nobody allowed.
            .max_redirects(0)
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        let mut req = ureq::http::Request::builder().method(method).uri(url);
        if let Some(h) = host {
            req = req.header("Host", h);
        }
        if !body.is_empty() {
            req = req.header("Content-Type", kind);
        }
        let req = req
            .body(body.to_owned())
            .map_err(|_| "That address is wrong.".to_owned())?;
        let mut got = agent
            .run(req)
            .map_err(|_| "The device did not answer.".to_owned())?;
        if !got.status().is_success() {
            return Err(format!("The device said no ({}).", got.status().as_u16()));
        }
        got.body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_string()
            .map_err(|_| "The answer could not be read.".to_owned())
    }

    fn program(&self, name: &str, args: &[String]) -> Result<(), String> {
        system::script(name, args)
    }

    fn own(&self, what: &str) -> Result<(), String> {
        self.own.act(what, "")
    }

    fn keys(&self, codes: &[u16]) {
        (self.press)(codes);
    }

    fn sound(&self, id: &str) -> Result<(), String> {
        match &self.sounds {
            Some(s) => s.tap(id).map_err(|f| f.message),
            None => Err("The soundboard is not ready yet.".to_owned()),
        }
    }

    fn happened(&self, plugin: &str, event: &str) {
        let _ = self
            .heard
            .send(Happened::Plugin(plugin.to_owned(), event.to_owned()));
    }
}

pub struct Autos {
    talk: Talk,
    runner: Arc<DeckRunner>,
    own: Arc<Own>,
    plugins: Arc<Plugins>,
    sounds: Option<Arc<Sounds>>,
    rules: Mutex<Rules>,
    log: Mutex<VecDeque<Value>>,
    /// What takes back a rule that is not over yet.
    back: Mutex<HashMap<String, Vec<DeckStep>>>,
    page: Mutex<Option<Arc<Watched>>>,
    heard: mpsc::UnboundedSender<Happened>,
}

fn grab<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Autos {
    /// With `live` it looks at this computer all the time. Tests bring their own events.
    pub fn new(
        talk: &Talk,
        runner: &Arc<DeckRunner>,
        own: &Arc<Own>,
        press: Press,
        sounds: Option<&Arc<Sounds>>,
        live: bool,
    ) -> Arc<Self> {
        let (heard, mut news) = mpsc::unbounded_channel();
        let outside = Computer {
            own: Arc::clone(own),
            press,
            sounds: sounds.cloned(),
            heard: heard.clone(),
        };
        let me = Arc::new(Self {
            talk: talk.clone(),
            runner: Arc::clone(runner),
            own: Arc::clone(own),
            plugins: Plugins::open(&talk.dir, Arc::new(outside)),
            sounds: sounds.cloned(),
            rules: Mutex::new(Rules::new(load_json_or_default(&talk.dir, FILE))),
            log: Mutex::new(load_json_or_default(&talk.dir, LOG_FILE)),
            back: Mutex::default(),
            page: Mutex::new(None),
            heard,
        });
        let weak = Arc::downgrade(&me);
        *grab(&me.page) = Some(Watched::new(
            talk,
            "auto",
            Duration::from_secs(2),
            move || weak.upgrade().map_or(Value::Null, |m| m.show()),
        ));
        me.plugins_changed();
        let weak = Arc::downgrade(&me);
        talk.rt.spawn(async move {
            let mut programs = Programs::default();
            let mut tick = tokio::time::interval(LOOK_EVERY);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                let news = tokio::select! {
                    n = news.recv() => match n {
                        Some(n) => Some(n),
                        None => return,
                    },
                    _ = tick.tick(), if live => None,
                };
                let Some(me) = weak.upgrade() else { return };
                if news.is_none() && !grab(&me.rules).all.iter().any(|r| r.on) {
                    continue;
                }
                let me2 = Arc::clone(&me);
                let got = tokio::task::spawn_blocking(move || {
                    let w = me2.world(&mut programs);
                    (programs, w)
                })
                .await;
                let Ok((p, w)) = got else { return };
                programs = p;
                let now = Instant::now();
                let todo = match &news {
                    Some(n) => grab(&me.rules).hear(n, &w, now),
                    None => grab(&me.rules).look(&w, now),
                };
                for d in todo {
                    me.go(d);
                }
            }
        });
        me
    }

    pub fn plugins(&self) -> &Arc<Plugins> {
        &self.plugins
    }

    fn poke(&self) {
        if let Some(p) = grab(&self.page).as_ref() {
            p.poke();
        }
    }

    /// Only looks at what a rule needs, because some of it takes work.
    fn world(&self, programs: &mut Programs) -> World {
        let (mut apps, mut camera, mut mic) = (false, false, false);
        for r in grab(&self.rules).all.iter().filter(|r| r.on) {
            match &r.when {
                Trigger::App { .. } | Trigger::Game => apps = true,
                Trigger::InUse { what } if what == "mic" => mic = true,
                Trigger::InUse { .. } => camera = true,
                _ => {}
            }
            apps = apps
                || r.only
                    .iter()
                    .any(|c| matches!(c, crate::auto::Condition::App { .. }));
        }
        let (apps, game) = if apps {
            programs.now()
        } else {
            (Vec::new(), false)
        };
        let phones = {
            let s = self.own.state.borrow();
            s.devices
                .iter()
                .filter(|d| d.kind.is_phone() && d.link == LinkStatus::Connected)
                .map(|d| {
                    let p = Phone {
                        battery: d.battery,
                        charging: d.charging,
                    };
                    (d.id.clone(), p)
                })
                .collect()
        };
        World {
            at: chrono::Local::now(),
            apps,
            game,
            phones,
            camera: camera && camera_in_use(),
            mic: mic && mic_in_use(),
        }
    }

    fn note(&self, r: &Rule, ok: bool, why: &str) {
        let list = {
            let mut l = grab(&self.log);
            l.push_front(json!({
                "at": now_ms(), "id": r.id, "name": r.name, "ok": ok, "why": why,
            }));
            l.truncate(MOST_LOG);
            l.clone()
        };
        if let Err(e) = write_json_atomic(&self.talk.dir, LOG_FILE, &list) {
            log::warn!("the list of what ran was not saved: {e}");
        }
        self.poke();
    }

    fn go(self: &Arc<Self>, d: Do) {
        let (id, end) = match &d {
            Do::Start(id) => (id, false),
            Do::End(id) => (id, true),
            Do::TooOften(id) => {
                let r = grab(&self.rules).get(id).cloned();
                if let Some(r) = r {
                    self.note(
                        &r,
                        false,
                        "It ran ten times in a minute, so it takes a break.",
                    );
                }
                return;
            }
        };
        let Some(r) = grab(&self.rules).get(id).cloned() else {
            return;
        };
        let me = Arc::clone(self);
        self.talk.rt.spawn(async move {
            let _ = me.run(r, end).await;
        });
    }

    /// Runs the steps of a rule, or takes them back.
    async fn run(&self, r: Rule, end: bool) -> Result<(), String> {
        grab(&self.rules).busy(&r.id, true, Instant::now());
        let steps = if end {
            grab(&self.back).remove(&r.id).unwrap_or_default()
        } else {
            if r.undo {
                let loud = r.then.iter().any(|s| s.kind == "volume");
                let volume = loud.then(|| audio::volume().ok()).flatten().map(|v| v.0);
                let mut back: Vec<_> = r.then.iter().filter_map(|s| inverse(s, volume)).collect();
                back.reverse();
                grab(&self.back).insert(r.id.clone(), back);
            }
            r.then.clone()
        };
        let (_keep, mut stop) = watch::channel(false);
        // One step that fails, like muting an app that is not there, does not end the rest.
        let mut why = Vec::new();
        for s in &steps {
            let got = self
                .runner
                .run_steps(&r.id, std::slice::from_ref(s), r.scripts, &mut stop)
                .await;
            if let DeckRunOutcome::Failed(f) = got {
                why.push(f.reason);
            }
        }
        grab(&self.rules).busy(&r.id, false, Instant::now());
        if !end {
            self.note(&r, why.is_empty(), &why.join(" "));
        }
        if why.is_empty() {
            Ok(())
        } else {
            Err(why.join(" "))
        }
    }

    fn save(&self) -> Result<Value, AppFailure> {
        let all = grab(&self.rules).all.clone();
        write_json_atomic(&self.talk.dir, FILE, &all).map_err(AppFailure::from)?;
        self.poke();
        for phone in self.own.phones() {
            self.brought(&phone.0);
        }
        Ok(Value::Null)
    }

    /// `trusted` is the window of this computer. Only it can allow scripts.
    fn put(&self, v: &JsonMap, trusted: bool) -> Result<Value, AppFailure> {
        let mut r: Rule = v
            .get("rule")
            .and_then(|r| serde_json::from_value(r.clone()).ok())
            .filter(|r: &Rule| !r.id.is_empty())
            .ok_or_else(|| AppFailure::of(FailureCode::NotFound))?;
        {
            let mut rules = grab(&self.rules);
            let old = rules.get(&r.id);
            if !trusted {
                let same = |a: &Rule, b: &Rule| {
                    let s = |r: &Rule| {
                        r.then
                            .iter()
                            .filter(|s| s.kind == "script")
                            .cloned()
                            .collect::<Vec<_>>()
                    };
                    s(a) == s(b)
                };
                r.scripts = old.is_some_and(|o| o.scripts && same(o, &r));
            }
            if old.is_none() && rules.all.len() >= MOST_RULES {
                return Err(failed(FailureCode::Refused, "That are enough automations."));
            }
            rules.put(r);
        }
        self.save()
    }

    fn show(&self) -> Value {
        json!({
            "rules": grab(&self.rules).all,
            "log": *grab(&self.log),
            "plugins": self.plugins.show(),
        })
    }

    /// Voices, layouts and sounds of plugins go to where they are used.
    fn plugins_changed(&self) {
        if let Some(s) = &self.sounds {
            let more = self
                .plugins
                .sounds()
                .into_iter()
                .map(|(page, s, file)| {
                    let pad = Pad {
                        id: format!("plugin:{page}:{}", s.file),
                        label: s.label,
                        icon: s.icon,
                        page,
                        volume: 1.0,
                        ..Pad::default()
                    };
                    (pad, file)
                })
                .collect();
            s.set_more(more);
        }
        if let Some(me) = grab(&self.page).as_ref() {
            me.poke();
        }
        for phone in self.own.phones() {
            self.brought(&phone.0);
        }
        self.brought(&String::new());
    }

    fn brought(&self, to: &Who) {
        let has =
            |is: fn(&Trigger) -> bool| grab(&self.rules).all.iter().any(|r| r.on && is(&r.when));
        // The phone only counts steps and listens for tags when a rule waits for it.
        let v = json!({
            "voices": self.plugins.voices(),
            "layouts": self.plugins.layouts(),
            "walk": has(|t| matches!(t, Trigger::Walk)),
            "tags": has(|t| matches!(t, Trigger::Tag { .. })),
        });
        self.talk.tell(to, "plugins", v);
    }
}

/// `auto {on}`, `auto.put {rule}`, `auto.remove {id}`, `auto.run {id}`, and from a phone
/// `auto.tag {id}` and `auto.walk`.
pub struct AutoFeature(pub Arc<Autos>);

impl Feature for AutoFeature {
    fn topic(&self) -> &'static str {
        "auto"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let me = Arc::clone(&self.0);
        let trusted = from.is_empty();
        match topic {
            "auto" => {
                if let Some(p) = grab(&me.page).as_ref() {
                    p.on(from, &v);
                }
            }
            "auto.put" => {
                in_background(&self.0.talk, from, topic, v, move |v| me.put(v, trusted));
            }
            "auto.remove" => {
                in_background(&self.0.talk, from, topic, v, move |v| {
                    grab(&me.rules).remove(text(v, "id"));
                    grab(&me.back).remove(text(v, "id"));
                    me.save()
                });
            }
            "auto.run" => {
                let (from, topic) = (from.clone(), topic.to_owned());
                self.0.talk.rt.spawn(async move {
                    let r = grab(&me.rules).get(text(&v, "id")).cloned();
                    let got = match r {
                        Some(r) => me
                            .run(r, false)
                            .await
                            .map(|()| Value::Null)
                            .map_err(|e| failed(FailureCode::Refused, e)),
                        None => Err(failed(FailureCode::NotFound, "That automation is gone.")),
                    };
                    me.talk.answer(&from, &topic, &v, got);
                });
            }
            "auto.tag" | "auto.walk" => {
                let what = if topic == "auto.walk" {
                    Happened::Walk
                } else {
                    Happened::Tag(text(&v, "id").to_owned())
                };
                let known = match &what {
                    Happened::Tag(id) => grab(&me.rules)
                        .all
                        .iter()
                        .any(|r| r.on && matches!(&r.when, Trigger::Tag { id: i, .. } if i == id)),
                    _ => true,
                };
                let _ = me.heard.send(what);
                me.talk
                    .answer(from, topic, &v, Ok(json!({ "known": known })));
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        if let Some(p) = grab(&self.0.page).as_ref() {
            p.gone(who);
        }
    }
}

/// `plugins` answers with voices and layouts. The rest is `plugins.get {id}`, `.add {path}`,
/// `.remove {id}`, `.allow {id}`, `.turn {id, on}`, `.set {id, key, value}`, `.again`, `.make`.
pub struct PluginsFeature(pub Arc<Autos>);

impl Feature for PluginsFeature {
    fn topic(&self) -> &'static str {
        "plugins"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let me = Arc::clone(&self.0);
        if topic == "plugins" {
            me.brought(from);
            return;
        }
        let trusted = from.is_empty();
        let t = topic.to_owned();
        in_background(&self.0.talk, from, topic, v, move |v| {
            let p = &me.plugins;
            let id = text(v, "id");
            let here = |what: &str| {
                trusted.then_some(()).ok_or_else(|| {
                    failed(FailureCode::Refused, format!("{what} on your computer."))
                })
            };
            let got = match t.as_str() {
                "plugins.get" => p.get(id).map(|()| Value::Null),
                "plugins.add" => {
                    here("Add it")?;
                    p.add(std::path::Path::new(text(v, "path")))
                        .map(|id| json!({ "id": id }))
                }
                "plugins.allow" => {
                    here("Allow it")?;
                    p.allow(id).map(|()| Value::Null)
                }
                "plugins.remove" => p.remove(id).map(|()| Value::Null),
                "plugins.turn" => p.set_on(id, flag(v, "on")).map(|()| Value::Null),
                "plugins.set" => p
                    .set(id, text(v, "key"), text(v, "value"))
                    .map(|()| Value::Null),
                "plugins.again" => {
                    p.reload();
                    Ok(Value::Null)
                }
                "plugins.make" => {
                    here("Make one")?;
                    p.template().and_then(|d| {
                        system::open(&d.to_string_lossy())?;
                        Ok(json!({ "path": d }))
                    })
                }
                _ => return Err(AppFailure::of(FailureCode::NotSupported)),
            };
            me.plugins_changed();
            got.map_err(|e| failed(FailureCode::Refused, e))
        });
    }
}

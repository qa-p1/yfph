//! The hotkeys of yfph and of the soundboard, and notifications for the window.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};

use serde_json::{json, Value};

use yfph_core::model::{FailureCode, JsonMap};

use super::deck::Own;
use super::sound::Sounds;
use super::watch::Watched;
use super::{failed, in_background, text, Feature, Talk, Who};
use crate::apps::notify;
use crate::hotkeys::{split, Fired, Hotkeys, Want};
use crate::session::{load_json_or_default, write_json_atomic};

const FILE: &str = "hotkeys.json";

/// What a hotkey can do, its name, and the letter that it has with Ctrl and Alt at first.
const ALL: &[(&str, &str, u16)] = &[
    ("mute", "Mute yfph Mic", 16),
    ("camera", "Camera on or off", 25),
    ("next_camera", "Next camera", 6),
    ("ring", "Ring my phone", 21),
    ("stop_all", "Stop all", 27),
];

/// `hotkeys {on}`, `hotkeys.set {id, keys}`. No keys turn one off.
pub struct HotkeysFeature {
    talk: Talk,
    inner: Arc<Inner>,
    page: Arc<Watched>,
}

struct Inner {
    talk: Talk,
    sounds: Option<Arc<Sounds>>,
    own: Mutex<BTreeMap<String, Vec<u16>>>,
    why: Mutex<HashMap<String, String>>,
    system: Mutex<Box<dyn Hotkeys>>,
}

fn grab<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `224,226,30`, as the soundboard keeps it.
fn codes(s: &str) -> Vec<u16> {
    s.split(',').filter_map(|c| c.trim().parse().ok()).collect()
}

impl Inner {
    fn keys(&self, id: &str, first: u16) -> Vec<u16> {
        grab(&self.own)
            .get(id)
            .cloned()
            .unwrap_or_else(|| vec![224, 226, first])
    }

    fn wants(&self) -> Vec<Want> {
        let own = ALL.iter().map(|(id, name, first)| Want {
            id: (*id).to_owned(),
            text: (*name).to_owned(),
            keys: self.keys(id, *first),
        });
        let pads = self.sounds.iter().flat_map(|s| s.pads()).map(|p| Want {
            id: format!("sound:{}", p.id),
            text: format!("Play {}", p.label),
            keys: codes(&p.keys),
        });
        own.chain(pads)
            .filter(|w| split(&w.keys).is_some())
            .collect()
    }

    fn apply(&self) {
        let all = self.wants();
        // Two for the same keys: the first one has them.
        let mut seen: Vec<(u8, u16)> = Vec::new();
        let mut twice = HashMap::new();
        let mut once = Vec::new();
        for w in all {
            let Some(k) = split(&w.keys) else { continue };
            if seen.contains(&k) {
                twice.insert(w.id, "Something else in yfph has these keys.".to_owned());
            } else {
                seen.push(k);
                once.push(w);
            }
        }
        let mut why = grab(&self.system).set(&once);
        why.extend(twice);
        *grab(&self.why) = why;
    }

    fn show(&self) -> Value {
        let why = grab(&self.why).clone();
        let keys: Vec<Value> = ALL
            .iter()
            .map(|(id, name, first)| {
                json!({ "id": id, "name": name, "keys": self.keys(id, *first), "why": why.get(*id) })
            })
            .collect();
        json!({ "keys": keys })
    }
}

impl HotkeysFeature {
    pub fn new(
        talk: &Talk,
        own: &Arc<Own>,
        sounds: Option<&Arc<Sounds>>,
        make: impl FnOnce(Fired) -> Box<dyn Hotkeys>,
    ) -> Self {
        let (does, plays, tells) = (Arc::clone(own), sounds.cloned(), talk.clone());
        let fired: Fired = Arc::new(move |id| {
            let got = match (id.strip_prefix("sound:"), &plays) {
                (Some(pad), Some(s)) => s.tap(pad).map_err(|f| f.message),
                _ => does.act(id, ""),
            };
            if let Err(e) = got {
                tells.notice(e);
            }
        });
        let inner = Arc::new(Inner {
            talk: talk.clone(),
            sounds: sounds.cloned(),
            own: Mutex::new(load_json_or_default(&talk.dir, FILE)),
            why: Mutex::default(),
            system: Mutex::new(make(fired)),
        });
        let weak = Arc::downgrade(&inner);
        let page = Watched::new(
            talk,
            "hotkeys",
            std::time::Duration::from_secs(5),
            move || weak.upgrade().map_or(Value::Null, |i| i.show()),
        );
        let first = Arc::clone(&inner);
        talk.rt.spawn_blocking(move || first.apply());
        if let Some(s) = sounds {
            // The person changed the keys of a sound.
            let weak = Arc::downgrade(&inner);
            s.on_change(Box::new(move || {
                if let Some(i) = weak.upgrade() {
                    let rt = i.talk.rt.clone();
                    rt.spawn_blocking(move || i.apply());
                }
            }));
        }
        Self {
            talk: talk.clone(),
            inner,
            page,
        }
    }
}

impl Feature for HotkeysFeature {
    fn topic(&self) -> &'static str {
        "hotkeys"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        if topic == "hotkeys" {
            self.page.on(from, &v);
            return;
        }
        let (inner, page) = (Arc::clone(&self.inner), Arc::clone(&self.page));
        in_background(&self.talk, from, topic, v, move |v| {
            let id = text(v, "id").to_owned();
            if !ALL.iter().any(|(i, ..)| *i == id) {
                return Err(failed(FailureCode::NotFound, "There is no such hotkey."));
            }
            let keys: Vec<u16> = v
                .get("keys")
                .and_then(|k| serde_json::from_value(k.clone()).ok())
                .unwrap_or_default();
            if !keys.is_empty() && split(&keys).is_none() {
                return Err(failed(
                    FailureCode::Refused,
                    "Use Ctrl, Alt or Windows together with one other key.",
                ));
            }
            let before = grab(&inner.own).insert(id.clone(), keys);
            inner.apply();
            if let Some(why) = grab(&inner.why).get(&id).cloned() {
                // The old ones worked, so they come back.
                match before {
                    Some(b) => grab(&inner.own).insert(id, b),
                    None => grab(&inner.own).remove(&id),
                };
                inner.apply();
                return Err(failed(FailureCode::Refused, why));
            }
            let own = grab(&inner.own).clone();
            write_json_atomic(&inner.talk.dir, FILE, &own)?;
            page.poke();
            Ok(Value::Null)
        });
    }

    fn on_gone(&self, who: &Who) {
        self.page.gone(who);
    }
}

/// `notify {title, text}` from the window, which cannot show any itself.
pub struct Notify;

impl Feature for Notify {
    fn topic(&self) -> &'static str {
        "notify"
    }

    fn on_tell(&self, from: &Who, _: &str, v: JsonMap) {
        if from.is_empty() {
            notify::show(text(&v, "title"), text(&v, "text"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_sounds_are_read() {
        assert_eq!(codes("224,226, 30"), [224, 226, 30]);
        assert!(codes("").is_empty());
        for (_, _, first) in ALL {
            assert!(split(&[224, 226, *first]).is_some());
        }
    }
}

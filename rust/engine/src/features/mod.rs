//! Features that talk in `tell` messages: the PC monitor, app volumes, photos and so on.
//!
//! A message has a topic and a small map. It comes from a phone, or from the yfph window on this
//! computer. A question carries `q`; its answer has the same topic and the same `q`.

pub mod access;
pub mod auto;
pub mod avatar;
pub mod clip;
pub mod deck;
pub mod dictate;
pub mod edge;
pub mod files;
pub mod guard;
pub mod home;
pub mod keys;
pub mod look;
pub mod pads;
pub mod party;
pub mod pc;
pub mod phone;
pub mod scan;
pub mod screens;
pub mod shoot;
pub mod slides;
pub mod sound;
pub mod tv;
pub mod wall;
pub mod watch;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{Map, Value};
use tokio::sync::broadcast;

use yfph_core::hub::Hub;
use yfph_core::message::{Command, Message};
use yfph_core::model::{AppFailure, CoreEvent, DeviceId, FailureCode, JsonMap};

/// Runs a command as if the person had given it in the window.
pub type Run = Arc<dyn Fn(Command) + Send + Sync>;
/// Presses keys together, as USB codes.
pub type Press = Arc<dyn Fn(&[u16]) + Send + Sync>;

/// Writes at the cursor of the computer, after taking away as many signs.
pub type TypeText = Arc<dyn Fn(&str, u32) + Send + Sync>;

/// Who a message is from or for. Empty: the yfph window on this computer.
pub type Who = DeviceId;

/// Sends messages of features to phones and to the window.
#[derive(Clone)]
pub struct Talk {
    hub: Arc<Hub>,
    events: broadcast::Sender<CoreEvent>,
    pub dir: PathBuf,
    pub rt: tokio::runtime::Handle,
}

impl Talk {
    pub fn new(hub: Arc<Hub>, events: broadcast::Sender<CoreEvent>, dir: PathBuf) -> Self {
        Self {
            hub,
            events,
            dir,
            rt: tokio::runtime::Handle::current(),
        }
    }

    pub fn events(&self) -> &broadcast::Sender<CoreEvent> {
        &self.events
    }

    pub fn tell(&self, to: &Who, topic: &str, v: Value) {
        let v = match v {
            Value::Object(m) => m,
            other => Map::from_iter([("v".to_owned(), other)]),
        };
        let topic = topic.to_owned();
        if to.is_empty() {
            let _ = self.events.send(CoreEvent::Told {
                from: String::new(),
                topic,
                v,
            });
        } else {
            self.hub.send(to, Message::Tell { topic, v });
        }
    }

    /// Answers a question. Nothing is sent when nobody asked.
    pub fn answer(&self, to: &Who, topic: &str, asked: &JsonMap, got: Result<Value, AppFailure>) {
        let Some(q) = asked.get("q") else { return };
        let mut v = match got {
            Ok(Value::Object(m)) => m,
            Ok(Value::Null) => Map::new(),
            Ok(other) => Map::from_iter([("v".to_owned(), other)]),
            Err(f) => Map::from_iter([(
                "error".to_owned(),
                serde_json::to_value(f).unwrap_or(Value::Null),
            )]),
        };
        v.insert("q".to_owned(), q.clone());
        self.tell(to, topic, Value::Object(v));
    }
}

/// One feature. Everything here is called from async code, so slow work goes to a thread.
pub trait Feature: Send + Sync {
    /// The topics it answers to. `photos` also gets `photos.list`.
    fn topic(&self) -> &'static str;
    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap);
    /// A phone went away, or the window closed (then `who` is empty).
    fn on_gone(&self, _who: &Who) {}
}

#[derive(Default)]
pub struct Features {
    by_topic: OnceLock<HashMap<&'static str, Arc<dyn Feature>>>,
    early: Mutex<Vec<(Who, String, JsonMap)>>,
}

impl Features {
    pub fn set(&self, all: Vec<Arc<dyn Feature>>) {
        let _ = self
            .by_topic
            .set(all.into_iter().map(|f| (f.topic(), f)).collect());
        let early = std::mem::take(&mut *self.early.lock().unwrap_or_else(|e| e.into_inner()));
        for (who, topic, v) in early {
            self.on_tell(&who, &topic, v);
        }
    }

    /// False when no feature knows the topic. Then it is meant for the window.
    pub fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) -> bool {
        let Some(map) = self.by_topic.get() else {
            let mut e = self.early.lock().unwrap_or_else(|e| e.into_inner());
            if e.len() < 64 {
                e.push((from.clone(), topic.to_owned(), v));
            }
            return true;
        };
        let head = topic.split('.').next().unwrap_or(topic);
        match map.get(head) {
            Some(f) => {
                f.on_tell(from, topic, v);
                true
            }
            None => false,
        }
    }

    pub fn on_gone(&self, who: &Who) {
        for f in self.by_topic.get().into_iter().flat_map(HashMap::values) {
            f.on_gone(who);
        }
    }
}

/// Runs slow work of a feature on a thread of its own and answers with the result.
pub fn in_background(
    talk: &Talk,
    who: &Who,
    topic: &str,
    asked: JsonMap,
    work: impl FnOnce(&JsonMap) -> Result<Value, AppFailure> + Send + 'static,
) {
    let (talk2, who, topic) = (talk.clone(), who.clone(), topic.to_owned());
    talk.rt.spawn_blocking(move || {
        let got = work(&asked);
        talk2.answer(&who, &topic, &asked, got);
    });
}

pub fn text<'a>(v: &'a JsonMap, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub fn number(v: &JsonMap, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64)
}

pub fn flag(v: &JsonMap, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub fn failed(code: FailureCode, why: impl Into<String>) -> AppFailure {
    AppFailure::new(code, why, None)
}

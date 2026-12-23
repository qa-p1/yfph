//! This computer itself: how busy it is, power, its apps, and setups that a phone asks for.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use yfph_core::model::{AppFailure, CoreEvent, FailureCode, JsonMap};

use super::watch::Watched;
use super::{failed, in_background, number, text, Feature, Talk, Who};
use crate::apps::power::{PowerAction, PowerScheduler};
use crate::apps::system;
use crate::stats::StatsSampler;

pub struct Monitor(Arc<Watched>);

impl Monitor {
    pub fn new(talk: &Talk) -> Self {
        let mut sampler: Option<(StatsSampler, Instant)> = None;
        Self(Watched::new(
            talk,
            "stats",
            Duration::from_secs(1),
            move || {
                let (s, last) =
                    sampler.get_or_insert_with(|| (StatsSampler::new(), Instant::now()));
                let secs = last.elapsed().as_secs_f32().max(0.2);
                *last = Instant::now();
                json!(s.sample(secs))
            },
        ))
    }
}

impl Feature for Monitor {
    fn topic(&self) -> &'static str {
        "stats"
    }

    fn on_tell(&self, from: &Who, _: &str, v: JsonMap) {
        self.0.on(from, &v);
    }

    fn on_gone(&self, who: &Who) {
        self.0.gone(who);
    }
}

/// Does it right now. Separate, so that tests do not switch the machine off.
pub type DoPower = Arc<dyn Fn(PowerAction) -> Result<(), String> + Send + Sync>;

pub fn real_power() -> DoPower {
    Arc::new(|a| match a {
        PowerAction::Lock => system::lock(),
        PowerAction::Sleep => system::sleep(),
        PowerAction::Restart => system::restart(),
        PowerAction::ShutDown => system::shut_down(),
    })
}

/// `power {do, after}`, `power {cancel}`; everyone who looks gets `power {do, in}`.
pub struct Power {
    inner: Arc<PowerInner>,
}

struct PowerInner {
    talk: Talk,
    act: DoPower,
    plan: Mutex<PowerScheduler>,
    page: Mutex<Option<Arc<Watched>>>,
}

impl PowerInner {
    fn plan(&self) -> std::sync::MutexGuard<'_, PowerScheduler> {
        self.plan.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn page(&self) -> Option<Arc<Watched>> {
        self.page.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn macs() -> Vec<String> {
    sysinfo::Networks::new_with_refreshed_list()
        .map(|n| {
            n.values()
                .map(|d| d.mac_address().to_string())
                .filter(|m| m != "00:00:00:00:00:00")
                .collect()
        })
        .unwrap_or_default()
}

impl Power {
    pub fn new(talk: &Talk, act: DoPower) -> Self {
        let inner = Arc::new(PowerInner {
            talk: talk.clone(),
            act,
            plan: Mutex::new(PowerScheduler::new()),
            page: Mutex::new(None),
        });
        let weak = Arc::downgrade(&inner);
        let macs = macs();
        let page = Watched::new(talk, "power", Duration::from_secs(1), move || {
            let Some(me) = weak.upgrade() else {
                return Value::Null;
            };
            let plan = me.plan();
            let mut v = json!({ "macs": macs });
            if let Some(p) = plan.pending() {
                v["do"] = json!(p.action);
                v["in"] = json!(p
                    .execute_at
                    .saturating_duration_since(Instant::now())
                    .as_secs());
            }
            v
        });
        *inner.page.lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
        let weak = Arc::downgrade(&inner);
        talk.rt.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                let Some(me) = weak.upgrade() else { return };
                let due = me.plan().poll_due(Instant::now());
                if let Some(a) = due {
                    let act = Arc::clone(&me.act);
                    let events = me.talk.clone();
                    tokio::task::spawn_blocking(move || {
                        if let Err(e) = act(a) {
                            events.notice(e);
                        }
                    });
                }
            }
        });
        Self { inner }
    }
}

impl Feature for Power {
    fn topic(&self) -> &'static str {
        "power"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let page = self.inner.page();
        match topic {
            "power" => {
                if let Some(p) = &page {
                    p.on(from, &v);
                }
            }
            "power.cancel" => {
                self.inner.plan().cancel();
                self.inner.talk.answer(from, topic, &v, Ok(Value::Null));
            }
            "power.do" => {
                let got = match serde_json::from_value::<PowerAction>(json!(text(&v, "do"))) {
                    Ok(a) => {
                        let after = number(&v, "after").map(|s| s.clamp(0.0, 86_400.0) as u64);
                        self.inner.plan().schedule(a, after, Instant::now());
                        Ok(Value::Null)
                    }
                    Err(_) => Err(AppFailure::of(FailureCode::NotSupported)),
                };
                self.inner.talk.answer(from, topic, &v, got);
            }
            _ => {}
        }
        if let Some(p) = page {
            p.poke();
        }
    }

    fn on_gone(&self, who: &Who) {
        if let Some(p) = self.inner.page() {
            p.gone(who);
        }
    }
}

/// The apps of this computer: `apps.list`, `apps.open {what}`.
pub struct Apps(pub Talk);

impl Feature for Apps {
    fn topic(&self) -> &'static str {
        "apps"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let t = topic.to_owned();
        in_background(&self.0, from, topic, v, move |v| match t.as_str() {
            "apps.list" => Ok(json!({ "apps": system::installed() })),
            "apps.open" => system::open_app(text(v, "what"))
                .map(|()| Value::Null)
                .map_err(|e| failed(FailureCode::NotFound, e)),
            _ => Err(AppFailure::of(FailureCode::NotSupported)),
        });
    }
}

/// A phone found that something is not set up here: the window of yfph shows it.
pub struct AskSetup(pub Talk);

impl Feature for AskSetup {
    fn topic(&self) -> &'static str {
        "setup"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        self.0
            .tell(&Who::new(), "setup", json!({ "id": text(&v, "id") }));
        self.0.answer(from, topic, &v, Ok(Value::Null));
    }
}

impl Talk {
    /// A short message in the window of this computer.
    pub fn notice(&self, text: impl Into<String>) {
        let _ = self.events().send(CoreEvent::Toast {
            code: "notice".to_owned(),
            message: Some(text.into()),
        });
    }
}

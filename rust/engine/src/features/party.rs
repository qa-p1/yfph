//! Party: friends join with the browser of their phone, for as long as the role `party` is on.
//!
//! The settings of the role are the wishes of the host: `mode`, `pick`, `lock`, `started`. The state
//! has the address for the code, who is there, and who pressed the buzzer first.

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::watch;

use yfph_core::model::{AppFailure, CoreState, DeviceId, FailureCode, JsonMap, RoleId, RoleRun};

use super::watch::Watched;
use super::{number, Feature, Talk, Who};
use crate::media::host::OpenPad;
use crate::party::{Event, Party, Wish};

#[derive(Default)]
struct Inner {
    host: Option<DeviceId>,
    party: Option<Party>,
    started: bool,
    why: Option<String>,
}

pub struct Parties {
    talk: Talk,
    page: Arc<Watched>,
    inner: Mutex<Inner>,
    pads: OpenPad,
}

impl Parties {
    pub fn new(talk: &Talk, state: watch::Receiver<CoreState>, pads: OpenPad) -> Arc<Self> {
        let me = Arc::new_cyclic(|weak: &Weak<Self>| {
            let w = weak.clone();
            let page = Watched::new(talk, "party", Duration::from_secs(5), move || {
                w.upgrade().map_or(Value::Null, |m| m.show())
            });
            Self {
                talk: talk.clone(),
                page,
                inner: Mutex::default(),
                pads,
            }
        });
        talk.rt.spawn(follow(Arc::downgrade(&me), state));
        me
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn show(&self) -> Value {
        let g = self.lock();
        let Some(p) = &g.party else {
            return json!({ "on": false, "why": g.why });
        };
        let urls: Vec<String> = yfph_core::offer::local_addrs()
            .into_iter()
            .filter(std::net::IpAddr::is_ipv4)
            .map(|ip| format!("http://{ip}:{}/?k={}", p.port, p.key()))
            .collect();
        json!({
            "on": true, "url": urls.first(), "urls": urls, "players": p.players(),
            "winner": p.winner(), "started": g.started, "why": g.why,
        })
    }

    async fn wants(self: &Arc<Self>, wish: Option<(DeviceId, Wish)>) {
        let Some((host, wish)) = wish else {
            let old = {
                let mut g = self.lock();
                std::mem::take(&mut *g).party
            };
            if old.is_some() {
                drop(old);
                self.page.poke();
            }
            return;
        };
        let running = {
            let mut g = self.lock();
            g.started = wish.started;
            if g.host.as_ref() != Some(&host) {
                (g.host, g.party) = (Some(host), None);
            }
            if let Some(p) = &g.party {
                p.set(wish);
            }
            g.party.is_some()
        };
        if running {
            return;
        }
        let weak = Arc::downgrade(self);
        let tell = move |e: Event| {
            let Some(me) = weak.upgrade() else { return };
            match e {
                Event::Changed => {}
                Event::Board(v) => return me.talk.tell(&Who::default(), "board", v),
                // Told from a thread that holds nothing.
                Event::NoPad(why) => me.lock().why = Some(why),
            }
            me.page.poke();
        };
        // It opens without anything started, so that starting is a change like any other.
        let idle = Wish {
            started: false,
            ..wish
        };
        let got = Party::open(idle, Arc::clone(&self.pads), tell).await;
        {
            let mut g = self.lock();
            match got {
                Ok(p) => {
                    p.set(wish);
                    (g.party, g.why) = (Some(p), None);
                }
                Err(e) => {
                    log::warn!("party: {e}");
                    g.why = Some("The page for your friends could not be opened.".to_owned());
                }
            }
        }
        self.page.poke();
    }
}

fn wish(s: &CoreState) -> Option<(DeviceId, Wish)> {
    s.roles.iter().find_map(|(id, r)| {
        let role = r.get(&RoleId::Party)?;
        // A phone that is out of reach for a moment does not end the party.
        let on = matches!(role.run, RoleRun::On | RoleRun::Starting | RoleRun::Paused);
        let v = Value::Object(role.settings.clone());
        on.then(|| (id.clone(), serde_json::from_value(v).unwrap_or_default()))
    })
}

async fn follow(me: Weak<Parties>, mut state: watch::Receiver<CoreState>) {
    let mut last = None;
    loop {
        let now = wish(&state.borrow_and_update());
        if now != last {
            let Some(me) = me.upgrade() else { return };
            me.wants(now.clone()).await;
            last = now;
        }
        if state.changed().await.is_err() || me.strong_count() == 0 {
            return;
        }
    }
}

pub struct PartyFeature(pub Arc<Parties>);

impl Feature for PartyFeature {
    fn topic(&self) -> &'static str {
        "party"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let me = &self.0;
        let got = match topic {
            "party" => return me.page.on(from, &v),
            "party.again" => {
                if let Some(p) = &me.lock().party {
                    p.again();
                }
                Ok(json!({}))
            }
            "party.remove" => {
                if let (Some(p), Some(n)) = (&me.lock().party, number(&v, "n")) {
                    p.remove(n as u8);
                }
                Ok(json!({}))
            }
            _ => Err(AppFailure::of(FailureCode::NotSupported)),
        };
        me.talk.answer(from, topic, &v, got);
    }

    fn on_gone(&self, who: &Who) {
        self.0.page.gone(who);
    }
}

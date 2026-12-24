//! Sends something to everyone who has a page open that shows it, and does nothing otherwise.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::Notify;

use yfph_core::model::JsonMap;

use super::{flag, Talk, Who};

type Make = Box<dyn FnMut() -> Value + Send>;

struct Inner {
    who: HashSet<Who>,
    fresh: bool,
    running: bool,
}

/// `{"on": true}` starts it for a page, `{"on": false}` ends it.
pub struct Watched {
    talk: Talk,
    topic: &'static str,
    every: Duration,
    make: Arc<Mutex<Make>>,
    inner: Mutex<Inner>,
    now: Notify,
}

impl Watched {
    pub fn new(
        talk: &Talk,
        topic: &'static str,
        every: Duration,
        make: impl FnMut() -> Value + Send + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            talk: talk.clone(),
            topic,
            every,
            make: Arc::new(Mutex::new(Box::new(make))),
            inner: Mutex::new(Inner {
                who: HashSet::new(),
                fresh: false,
                running: false,
            }),
            now: Notify::new(),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn on(self: &Arc<Self>, who: &Who, v: &JsonMap) {
        if !flag(v, "on") {
            self.gone(who);
            return;
        }
        let start = {
            let mut g = self.lock();
            g.who.insert(who.clone());
            g.fresh = true;
            !std::mem::replace(&mut g.running, true)
        };
        if start {
            let me = Arc::clone(self);
            self.talk.rt.spawn(async move { me.run().await });
        } else {
            self.now.notify_one();
        }
    }

    pub fn gone(&self, who: &Who) {
        if self.lock().who.remove(who) {
            self.now.notify_one();
        }
    }

    pub fn watched(&self) -> bool {
        !self.lock().who.is_empty()
    }

    /// Looks again at once, because something was changed.
    pub fn poke(&self) {
        self.now.notify_one();
    }

    async fn run(&self) {
        let mut last = Value::Null;
        loop {
            let make = Arc::clone(&self.make);
            let got = tokio::task::spawn_blocking(move || {
                (make.lock().unwrap_or_else(|e| e.into_inner()))()
            })
            .await
            .unwrap_or(Value::Null);
            let to = {
                let mut g = self.lock();
                if g.who.is_empty() {
                    g.running = false;
                    return;
                }
                let fresh = std::mem::take(&mut g.fresh);
                if got != last || fresh {
                    g.who.iter().cloned().collect()
                } else {
                    Vec::new()
                }
            };
            for who in &to {
                self.talk.tell(who, self.topic, got.clone());
            }
            last = got;
            tokio::select! {
                () = tokio::time::sleep(self.every) => {}
                () = self.now.notified() => {}
            }
        }
    }
}

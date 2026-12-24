//! Which screens and windows this computer has, how they look, and whether somebody is there.

use std::sync::{Arc, Weak};
use std::time::Duration;

use base64::Engine;
use serde_json::json;

use yfph_core::model::{FailureCode, JsonMap};

use super::watch::Watched;
use super::{failed, in_background, number, Feature, Talk, Who};
use crate::media::host::MediaHost;
use crate::media::screen::shared::{smaller, Wish};
use crate::media::screen::{self, ScreenSource};
use crate::wall::class::jpeg;

/// `screens.list`, and `screens.shot {source, w}` for a small picture of one.
pub struct ScreenList {
    talk: Talk,
    host: Weak<MediaHost>,
}

impl ScreenList {
    pub fn new(talk: &Talk, host: Option<&Arc<MediaHost>>) -> Self {
        Self {
            talk: talk.clone(),
            host: host.map(Arc::downgrade).unwrap_or_default(),
        }
    }
}

impl Feature for ScreenList {
    fn topic(&self) -> &'static str {
        "screens"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let host = self.host.clone();
        match topic {
            "screens.list" => in_background(&self.talk, from, topic, v, move |_| {
                let mut all = screen::list();
                let mine = host.upgrade().map(|h| h.extras()).unwrap_or_default();
                for d in all["displays"].as_array_mut().into_iter().flatten() {
                    let of = mine
                        .iter()
                        .find(|(_, id)| Some(id.as_str()) == d["id"].as_str());
                    if let Some((phone, _)) = of {
                        d["phone"] = json!(phone.as_str());
                    }
                }
                Ok(all)
            }),
            "screens.shot" => in_background(&self.talk, from, topic, v, move |v| {
                let none = |why| failed(FailureCode::NotFound, why);
                let source: ScreenSource =
                    serde_json::from_value(v.get("source").cloned().unwrap_or_default())
                        .unwrap_or_default();
                #[cfg(target_os = "linux")]
                if screen::on_wayland() {
                    // Every look would open a question of the system.
                    return Err(none("This desktop asks before each look."));
                }
                let host = host.upgrade().ok_or_else(|| none("No pictures here."))?;
                let most = (number(v, "w").unwrap_or(640.0) as u32).clamp(160, 1_280);
                let (tx, rx) = std::sync::mpsc::channel();
                let wish = Wish {
                    fps: 5,
                    most,
                    part: None,
                };
                let view = host.watch_screen(&source, wish, move |f| {
                    let _ = tx.send(f);
                });
                let got = rx.recv_timeout(Duration::from_secs(4));
                drop(view);
                let f = got.map_err(|_| none("No picture came from that screen."))?;
                let jpg = jpeg(&smaller(&f, most, None), 74)
                    .ok_or_else(|| none("No picture came from that screen."))?;
                Ok(json!({ "jpg": base64::engine::general_purpose::STANDARD.encode(jpg) }))
            }),
            _ => {}
        }
    }
}

/// `rest` tells pages that want it when nobody is at the computer, so that they go dark with it.
pub struct Rest(Arc<Watched>);

impl Rest {
    pub fn new(talk: &Talk) -> Self {
        let every = Duration::from_secs(2);
        Self(Watched::new(
            talk,
            "rest",
            every,
            || json!({ "on": crate::apps::rest::resting() }),
        ))
    }
}

impl Feature for Rest {
    fn topic(&self) -> &'static str {
        "rest"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        if topic == "rest" {
            self.0.on(from, &v);
        }
    }

    fn on_gone(&self, who: &Who) {
        self.0.gone(who);
    }
}

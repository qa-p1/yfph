//! Presenting from the phone: what the audience sees, the notes, and pointing at it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use base64::Engine;
use serde_json::{json, Value};

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::watch::Watched;
use super::{failed, flag, number, text, Feature, Talk, Who};
use crate::apps::slides::SlideReader;
use crate::media::host::MediaHost;
use crate::media::screen::shared::{smaller, View, Wish};
use crate::media::screen::{self, Display, ScreenSource};
use crate::overlay::Overlay;
use crate::wall::class::{jpeg, rgb};

/// `slides {on}` tells what is shown, `slides.screen {id}` where. `slides.point {kind, x, y}`,
/// `slides.hide`, `slides.ink {x, y, new}` and `slides.clear` draw over it.
pub struct Slides {
    page: Arc<Watched>,
    talk: Talk,
    inner: Arc<Mutex<Inner>>,
    host: Weak<MediaHost>,
    program: Option<PathBuf>,
}

#[derive(Default)]
struct Inner {
    chosen: Option<String>,
    reader: Option<SlideReader>,
    view: Option<(String, View)>,
    over: Option<Overlay>,
    /// Whoever points at the moment. Their leaving takes it away.
    who: Option<Who>,
    /// This desktop cannot do it, so it is not tried again and again.
    refused: bool,
    lens: bool,
}

type Latest = Arc<Mutex<Option<Arc<crate::media::frame::Frame>>>>;

/// Slides go to the other screen when there is one, else to the only one.
pub fn slide_screen(all: &[Display], extras: &[String], chosen: Option<&str>) -> Option<Display> {
    if let Some(d) = all.iter().find(|d| Some(d.id.as_str()) == chosen) {
        return Some(d.clone());
    }
    let own: Vec<&Display> = all.iter().filter(|d| !extras.contains(&d.id)).collect();
    own.iter()
        .find(|d| !d.main)
        .or_else(|| own.first())
        .map(|d| (*d).clone())
}

fn lock(m: &Mutex<Inner>) -> std::sync::MutexGuard<'_, Inner> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn screens(host: &Weak<MediaHost>, chosen: Option<&str>) -> (Vec<Display>, Option<Display>) {
    let extras: Vec<String> = host
        .upgrade()
        .map(|h| h.extras().into_iter().map(|(_, id)| id).collect())
        .unwrap_or_default();
    let all = screen::displays();
    let at = slide_screen(&all, &extras, chosen);
    let own = all
        .into_iter()
        .filter(|d| !extras.contains(&d.id))
        .collect();
    (own, at)
}

impl Slides {
    pub fn new(talk: &Talk, host: &Arc<MediaHost>, program: Option<PathBuf>) -> Arc<Self> {
        let inner = Arc::<Mutex<Inner>>::default();
        let latest = Latest::default();
        let (state, weak) = (Arc::clone(&inner), Arc::downgrade(host));
        let page = Watched::new(talk, "slides", Duration::from_millis(900), move || {
            let mut g = lock(&state);
            let info = g.reader.get_or_insert_with(SlideReader::start).now();
            let (all, at) = screens(&weak, g.chosen.as_deref());
            let mut v = json!({
                "screens": all.iter().map(|d| json!({ "id": d.id, "name": d.name })).collect::<Vec<_>>(),
                "screen": at.as_ref().map(|d| d.id.clone()),
                "points": !g.refused,
                "ratio": at.as_ref().map(|d| f64::from(d.width) / f64::from(d.height.max(1))),
            });
            if let Some(i) = info {
                v["slide"] = json!(i);
            }
            if let (Some(d), Some(h)) = (at, weak.upgrade()) {
                if can_look() && g.view.as_ref().is_none_or(|(id, _)| *id != d.id) {
                    let to = Arc::clone(&latest);
                    *to.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    let wish = Wish {
                        fps: 3,
                        most: 640,
                        part: None,
                    };
                    let view =
                        h.watch_screen(&ScreenSource::Display(d.id.clone()), wish, move |f| {
                            *to.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
                        });
                    g.view = Some((d.id, view));
                }
                let f = latest.lock().unwrap_or_else(|e| e.into_inner()).clone();
                if let Some(jpg) = f.and_then(|f| jpeg(&smaller(&f, 640, None), 72)) {
                    v["jpg"] = json!(base64::engine::general_purpose::STANDARD.encode(jpg));
                }
            }
            v
        });
        Arc::new(Self {
            page,
            talk: talk.clone(),
            inner,
            host: Arc::downgrade(host),
            program,
        })
    }

    /// Nobody has the page open: nothing is looked at any more, and nothing stays on the screen.
    fn rest(&self) {
        if !self.page.watched() {
            let mut g = lock(&self.inner);
            g.view = None;
            g.reader = None;
        }
    }

    fn stop(&self) {
        let over = {
            let mut g = lock(&self.inner);
            g.who = None;
            g.lens = false;
            g.over.take()
        };
        // Its end takes a moment.
        if over.is_some() {
            self.talk.rt.spawn_blocking(move || drop(over));
        }
    }

    fn say(&self, from: &Who, line: &str) -> Result<Value, AppFailure> {
        let mut g = lock(&self.inner);
        if let Some(code) = g.over.as_mut().and_then(Overlay::ended) {
            g.over = None;
            g.refused = code == 2;
        }
        if g.refused {
            return Err(failed(
                FailureCode::NotSupported,
                "This desktop does not let programs draw over others.",
            ));
        }
        let (_, at) = screens(&self.host, g.chosen.as_deref());
        let Some(at) = at else {
            return Err(failed(FailureCode::NotFound, "There is no screen."));
        };
        if g.over.as_ref().is_some_and(|o| o.display != at) {
            g.over = None;
        }
        if g.over.is_none() {
            let program = self.program.as_ref();
            let opened = program.and_then(|p| Overlay::open(p, &at).ok());
            g.over = Some(opened.ok_or_else(|| {
                failed(
                    FailureCode::Unknown,
                    "The pointer could not start. Install yfph again on this computer.",
                )
            })?);
        }
        g.who = Some(from.clone());
        if let Some(o) = g.over.as_mut() {
            o.say(line);
        }
        Ok(json!({}))
    }

    /// The glass shows the screen as it was a moment ago, without the glass in it.
    fn lens(&self, on: bool) {
        let screen = {
            let mut g = lock(&self.inner);
            if g.lens == on {
                return;
            }
            g.lens = on;
            if !on {
                return;
            }
            g.over.as_ref().map(|o| o.display.id.clone())
        };
        let (Some(id), Some(host), true) = (screen, self.host.upgrade(), can_look()) else {
            return;
        };
        let (inner, dir) = (Arc::clone(&self.inner), self.talk.dir.clone());
        self.talk.rt.spawn_blocking(move || {
            let (tx, rx) = std::sync::mpsc::channel();
            let wish = Wish {
                fps: 5,
                most: 3_840,
                part: None,
            };
            let view = host.watch_screen(&ScreenSource::Display(id), wish, move |f| {
                let _ = tx.send(f);
            });
            let got = rx.recv_timeout(Duration::from_secs(2));
            drop(view);
            let Some((f, px)) = got.ok().and_then(|f| rgb(&f).map(|p| (f, p))) else {
                return;
            };
            let path = dir.join(format!("still{:08x}", rand::random::<u32>()));
            if std::fs::write(&path, px).is_ok() {
                if let Some(o) = lock(&inner).over.as_mut() {
                    o.say(&format!(
                        "still {} {} {}",
                        f.width,
                        f.height,
                        path.display()
                    ));
                }
            }
        });
    }
}

/// On Wayland each look would open a question of the system.
fn can_look() -> bool {
    #[cfg(target_os = "linux")]
    {
        !screen::on_wayland()
    }
    #[cfg(not(target_os = "linux"))]
    true
}

impl Feature for Arc<Slides> {
    fn topic(&self) -> &'static str {
        "slides"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let place = || {
            let n = |k| number(&v, k).unwrap_or(0.5).clamp(0.0, 1.0);
            (n("x"), n("y"))
        };
        let got = match topic {
            "slides" => {
                self.page.on(from, &v);
                if !flag(&v, "on") {
                    self.on_gone(from);
                }
                return;
            }
            "slides.screen" => {
                lock(&self.inner).chosen = Some(text(&v, "id").to_owned());
                self.page.poke();
                Ok(json!({}))
            }
            "slides.point" => {
                let (x, y) = place();
                let kind = match text(&v, "kind") {
                    "spotlight" => "spot",
                    "magnify" => "lens",
                    _ => "laser",
                };
                let got = self.say(from, &format!("{kind} {x:.5} {y:.5}"));
                if got.is_ok() {
                    self.lens(kind == "lens");
                }
                got
            }
            "slides.ink" => {
                let (x, y) = place();
                let new = u8::from(flag(&v, "new"));
                self.say(from, &format!("ink {x:.5} {y:.5} {new}"))
            }
            "slides.hide" | "slides.clear" => {
                let what = if topic == "slides.hide" {
                    "hide"
                } else {
                    "clear"
                };
                let mut g = lock(&self.inner);
                g.lens = false;
                if let Some(o) = g.over.as_mut() {
                    o.say(what);
                }
                Ok(json!({}))
            }
            _ => return,
        };
        self.talk.answer(from, topic, &v, got);
    }

    fn on_gone(&self, who: &Who) {
        self.page.gone(who);
        if lock(&self.inner).who.as_ref() == Some(who) {
            self.stop();
        }
        self.rest();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(id: &str, main: bool) -> Display {
        Display {
            id: id.into(),
            name: id.into(),
            x: 0,
            y: 0,
            width: 10,
            height: 10,
            main,
        }
    }

    #[test]
    fn slides_are_on_the_projector() {
        let all = [
            display("a", true),
            display("b", false),
            display("phone", false),
        ];
        let extras = ["phone".to_owned()];
        let at = |n: usize, chosen| slide_screen(&all[..n], &extras, chosen).map(|d| d.id);
        assert_eq!(at(1, None).as_deref(), Some("a"));
        assert_eq!(at(3, None).as_deref(), Some("b"));
        assert_eq!(at(3, Some("a")).as_deref(), Some("a"));
        assert_eq!(at(3, Some("gone")).as_deref(), Some("b"));
        assert_eq!(at(0, None), None);
    }
}

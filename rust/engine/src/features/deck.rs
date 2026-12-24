//! What the deck shows and does: which buttons are on, what stands in their corner, and the things
//! of yfph itself that a button, a key or a rule can do.

use std::sync::{Arc, Weak};
use std::time::Duration;

use serde_json::{json, Map, Value};
use tokio::sync::watch;

use yfph_core::message::Command;
use yfph_core::model::{
    AppFailure, CoreState, DeckButton, DeckStep, FailureCode, JsonMap, LinkStatus, RoleId, RoleRun,
};

use super::watch::Watched;
use super::{failed, flag, in_background, text, Feature, Run, Talk, Who};
use crate::apps::audio;
use crate::deck::{DeckRunOutcome, DeckRunner, ObsState};
use crate::media::host::MediaHost;

fn on(run: RoleRun) -> bool {
    matches!(run, RoleRun::On | RoleRun::Starting | RoleRun::Paused)
}

/// The things of yfph itself.
pub struct Own {
    pub state: watch::Receiver<CoreState>,
    pub run: Run,
    pub host: Weak<MediaHost>,
    pub talk: Talk,
}

/// What yfph does right now, as far as a button shows it.
#[derive(Default)]
struct Now {
    /// Null while there is no microphone.
    muted: Option<bool>,
    camera: bool,
}

impl Own {
    /// The phones whose `role` is on, with what `key` is set to there.
    fn live(&self, role: RoleId) -> Vec<(String, JsonMap)> {
        let s = self.state.borrow();
        s.roles
            .iter()
            .filter_map(|(id, r)| Some((id, r.get(&role)?)))
            .filter(|(_, r)| on(r.run))
            .map(|(id, r)| (id.clone(), r.settings.clone()))
            .collect()
    }

    /// The phones whose picture is a webcam, and what makes it one: a desk and an avatar are too.
    fn cameras(&self) -> Vec<(String, RoleId, JsonMap)> {
        [RoleId::Camera, RoleId::Scan, RoleId::Avatar]
            .into_iter()
            .flat_map(|r| self.live(r).into_iter().map(move |(id, s)| (id, r, s)))
            .filter(|(_, r, s)| *r != RoleId::Avatar || text(s, "send_as") != "vtuber")
            .collect()
    }

    pub fn phones(&self) -> Vec<(String, bool)> {
        let s = self.state.borrow();
        s.devices
            .iter()
            .filter(|d| d.kind.is_phone() && d.link == LinkStatus::Connected)
            .map(|d| (d.id.clone(), d.active))
            .collect()
    }

    /// The phone that is in use, or the first one that is connected.
    fn phone(&self) -> Result<String, String> {
        let all = self.phones();
        all.iter()
            .find(|p| p.1)
            .or(all.first())
            .map(|p| p.0.clone())
            .ok_or_else(|| "No phone is connected.".to_owned())
    }

    fn now(&self) -> Now {
        let mics = self.live(RoleId::Mic);
        Now {
            muted: (!mics.is_empty()).then(|| mics.iter().all(|(_, s)| flag(s, "muted"))),
            camera: !self.cameras().is_empty(),
        }
    }

    pub fn act(&self, what: &str, id: &str) -> Result<(), String> {
        let change = |phone_id: String, role, key: &str, v: Value| {
            (self.run)(Command::ChangeRole {
                phone_id,
                role,
                settings: Map::from_iter([(key.to_owned(), v)]),
            });
        };
        match what {
            "mute" | "mute_on" | "mute_off" => {
                let mics = self.live(RoleId::Mic);
                if mics.is_empty() {
                    if what == "mute_on" {
                        return Ok(());
                    }
                    (self.run)(Command::StartRole {
                        phone_id: self.phone()?,
                        role: RoleId::Mic,
                        settings: Map::from_iter([("muted".to_owned(), json!(false))]),
                    });
                    return Ok(());
                }
                let muted = match what {
                    "mute_on" => true,
                    "mute_off" => false,
                    _ => !mics.iter().all(|(_, s)| flag(s, "muted")),
                };
                for (phone, _) in mics {
                    change(phone, RoleId::Mic, "muted", json!(muted));
                }
            }
            "camera" | "camera_on" | "camera_off" => {
                let cams = self.cameras();
                if cams.is_empty() && what != "camera_off" {
                    (self.run)(Command::StartRole {
                        phone_id: self.phone()?,
                        role: RoleId::Camera,
                        settings: Map::new(),
                    });
                } else if what != "camera_on" {
                    for (phone_id, role, _) in cams {
                        (self.run)(Command::StopRole { phone_id, role });
                    }
                }
            }
            "next_camera" => {
                let cams = self.cameras();
                let Some((_, _, set)) = cams.first() else {
                    return Err("No camera is on.".to_owned());
                };
                let mut all: Vec<&str> = cams.iter().map(|(id, ..)| id.as_str()).collect();
                if flag(set, "with_screen") {
                    all.push("screen");
                }
                if all.len() < 2 {
                    return Err("Only one camera is on.".to_owned());
                }
                let at = all.iter().position(|id| *id == text(set, "active"));
                let next = all[(at.unwrap_or(0) + 1) % all.len()];
                if let Some(h) = self.host.upgrade() {
                    h.direct(&Map::from_iter([("active".to_owned(), json!(next))]));
                }
            }
            "ring" => (self.run)(Command::RingDevice { id: self.phone()? }),
            "stop_all" => (self.run)(Command::StopAll),
            "preset" => {
                if !self.state.borrow().presets.iter().any(|p| p.id == id) {
                    return Err("That preset is gone.".to_owned());
                }
                self.phone()?;
                (self.run)(Command::StartPreset { id: id.to_owned() });
            }
            "stop_preset" => (self.run)(Command::StopPreset),
            "start" | "stop" => {
                let role: RoleId = serde_json::from_value(json!(id))
                    .map_err(|_| "Choose what to start.".to_owned())?;
                let live = self.live(role);
                if what == "stop" {
                    for (phone_id, _) in live {
                        (self.run)(Command::StopRole { phone_id, role });
                    }
                } else if live.is_empty() {
                    (self.run)(Command::StartRole {
                        phone_id: self.phone()?,
                        role,
                        settings: Map::new(),
                    });
                }
            }
            "quiet" | "quiet_off" => {
                let on = what == "quiet";
                self.talk.tell(&self.phone()?, "quiet", json!({ "on": on }));
            }
            "say" => {
                self.talk.notice(id);
                for (phone, _) in self.phones() {
                    self.talk.tell(&phone, "say", json!({ "s": id }));
                }
            }
            _ => return Err("Choose what yfph should do.".to_owned()),
        }
        Ok(())
    }
}

/// `2:14` or `1:02:14`.
fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3_600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Whether a button is on, and what stands in its corner.
fn face(b: &DeckButton, now: &Now, obs: &ObsState, volume: Option<(f32, bool)>) -> (bool, String) {
    if b.slider {
        let t = volume.map_or_else(String::new, |(v, muted)| {
            if muted {
                "Off".to_owned()
            } else {
                format!("{}%", (v * 100.0).round())
            }
        });
        return (false, t);
    }
    let what = |s: &DeckStep| {
        s.args
            .get("do")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    for s in &b.tap {
        let name = s.args.get("name").and_then(Value::as_str);
        let got = match (s.kind.as_str(), what(s).as_str()) {
            ("obs", "stream" | "start_stream") => {
                let t = obs.streaming.then(|| clock(obs.stream_secs));
                Some((obs.streaming, t))
            }
            ("obs", "record" | "start_record") => {
                let t = obs.recording.then(|| clock(obs.record_secs));
                Some((obs.recording, t))
            }
            ("obs", "scene") => {
                Some((name.is_some() && obs.current_scene.as_deref() == name, None))
            }
            ("yfph", "mute") => {
                let t = now.muted.map(|m| if m { "Off" } else { "On" }.to_owned());
                Some((now.muted == Some(true), t))
            }
            ("yfph", "camera") => Some((now.camera, now.camera.then(|| "On".to_owned()))),
            ("media", _) if s.args.get("k") == Some(&json!("mute")) => {
                Some((volume.is_some_and(|v| v.1), None))
            }
            _ => None,
        };
        if let Some((on, t)) = got {
            return (on, t.unwrap_or_default());
        }
    }
    (false, String::new())
}

fn each<'a>(all: &'a [DeckButton], f: &mut dyn FnMut(&'a DeckButton)) {
    for b in all {
        f(b);
        each(b.folder.as_deref().unwrap_or_default(), f);
    }
}

/// - `deck {on}` tells `{on: [ids], corner: {id: text}}`.
/// - `deck.do {id, long}` runs a button and answers when it is done, or what went wrong.
/// - `deck.try {step}` runs one step, except scripts.
/// - `deck.obs` answers `{scenes, inputs}` of OBS.
/// - `deck.act {do, id}` does one thing of yfph itself.
pub struct DeckFeature {
    talk: Talk,
    runner: Arc<DeckRunner>,
    own: Arc<Own>,
    page: Arc<Watched>,
}

impl DeckFeature {
    pub fn new(talk: &Talk, runner: &Arc<DeckRunner>, own: &Arc<Own>) -> Self {
        let (r, o) = (Arc::clone(runner), Arc::clone(own));
        let page = Watched::new(talk, "deck", Duration::from_millis(1_000), move || {
            let deck = r.deck();
            let (mut obs, mut loud) = (false, false);
            for p in &deck.pages {
                each(&p.buttons, &mut |b| {
                    obs |= b.tap.iter().any(|s| s.kind == "obs");
                    loud |= b.slider || b.tap.iter().any(|s| s.kind == "media");
                });
            }
            let obs = if obs {
                r.host().obs_look().unwrap_or_default()
            } else {
                ObsState::default()
            };
            let volume = loud.then(|| audio::volume().ok()).flatten();
            let now = o.now();
            let mut lit = Vec::new();
            let mut corner = Map::new();
            for p in &deck.pages {
                each(&p.buttons, &mut |b| {
                    let (on, t) = face(b, &now, &obs, volume);
                    if on {
                        lit.push(b.id.clone());
                    }
                    if !t.is_empty() {
                        corner.insert(b.id.clone(), json!(t));
                    }
                });
            }
            json!({ "on": lit, "corner": corner })
        });
        Self {
            talk: talk.clone(),
            runner: Arc::clone(runner),
            own: Arc::clone(own),
            page,
        }
    }
}

fn went(o: DeckRunOutcome) -> Result<Value, AppFailure> {
    match o {
        DeckRunOutcome::Completed => Ok(json!({ "done": true })),
        DeckRunOutcome::Cancelled => Ok(json!({ "done": false })),
        DeckRunOutcome::NotFound => Err(failed(FailureCode::NotFound, "That button is gone.")),
        DeckRunOutcome::Failed(f) => Err(failed(FailureCode::Refused, f.reason)),
    }
}

impl Feature for DeckFeature {
    fn topic(&self) -> &'static str {
        "deck"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        match topic {
            "deck" => self.page.on(from, &v),
            "deck.do" | "deck.try" => {
                let (talk, runner) = (self.talk.clone(), Arc::clone(&self.runner));
                let (from, topic) = (from.clone(), topic.to_owned());
                let page = Arc::clone(&self.page);
                self.talk.rt.spawn(async move {
                    let got = if topic == "deck.do" {
                        runner.run(text(&v, "id"), flag(&v, "long")).await
                    } else {
                        let step = v
                            .get("step")
                            .and_then(|s| serde_json::from_value::<DeckStep>(s.clone()).ok());
                        let (_keep, mut stop) = watch::channel(false);
                        runner
                            .run_steps("", step.as_slice(), false, &mut stop)
                            .await
                    };
                    page.poke();
                    talk.answer(&from, &topic, &v, went(got));
                });
            }
            "deck.obs" => {
                let runner = Arc::clone(&self.runner);
                in_background(&self.talk, from, topic, v, move |_| {
                    let s = runner
                        .host()
                        .obs_look()
                        .map_err(|e| failed(FailureCode::NotFound, e))?;
                    Ok(json!({ "scenes": s.scenes, "inputs": s.inputs }))
                });
            }
            "deck.act" => {
                let (own, page) = (Arc::clone(&self.own), Arc::clone(&self.page));
                in_background(&self.talk, from, topic, v, move |v| {
                    own.act(text(v, "do"), text(v, "id"))
                        .map_err(|e| failed(FailureCode::Refused, e))?;
                    page.poke();
                    Ok(Value::Null)
                });
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        self.page.gone(who);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_show_what_is_on() {
        let b = |kind: &str, args: Value, slider: bool| -> DeckButton {
            serde_json::from_value(json!({
                "id": "b", "label": "B", "icon": "star", "color": "night", "slider": slider,
                "tap": [{ "kind": kind, "args": args }]
            }))
            .expect("button")
        };
        let obs = ObsState {
            streaming: true,
            stream_secs: 134,
            current_scene: Some("Game".into()),
            ..ObsState::default()
        };
        let mut now = Now {
            muted: Some(true),
            camera: false,
        };
        let go = |b: &DeckButton, now: &Now| face(b, now, &obs, Some((0.64, false)));
        let live = b("obs", json!({ "do": "stream" }), false);
        assert_eq!(go(&live, &now), (true, "2:14".into()));
        let scene = b("obs", json!({ "do": "scene", "name": "Game" }), false);
        assert_eq!(go(&scene, &now), (true, String::new()));
        let mic = b("yfph", json!({ "do": "mute" }), false);
        assert_eq!(go(&mic, &now), (true, "Off".into()));
        now.muted = None;
        assert_eq!(go(&mic, &now), (false, String::new()));
        let vol = b("volume", json!({ "by": 0.05 }), true);
        assert_eq!(go(&vol, &now), (false, "64%".into()));
        assert_eq!(clock(3_734), "1:02:14");
    }
}

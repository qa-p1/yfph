//! Rules: when this happens, do that. This file only decides; it sees the world through [`World`]
//! and does nothing by itself, so every rule can be tried with made-up events.

pub mod look;

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Local, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::json;

use yfph_core::model::{DeckStep, JsonMap};

/// A rule runs at most this often in a minute.
const MOST_A_MINUTE: usize = 10;
/// What a rule changed itself does not start it again for this long.
const OWN_ECHO: Duration = Duration::from_secs(4);

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Trigger {
    /// An app opens, or closes.
    App {
        name: String,
        #[serde(default = "yes")]
        open: bool,
    },
    /// Any game starts.
    Game,
    /// A phone connects, or leaves. An empty id is any phone.
    Device {
        #[serde(default)]
        id: String,
        #[serde(default = "yes")]
        here: bool,
    },
    /// The phone counted the steps of a walk.
    Walk,
    /// A phone was held to a tag.
    Tag {
        id: String,
        #[serde(default)]
        name: String,
    },
    /// Every day at a time, or on some days. Monday is 1.
    Time {
        at: String,
        #[serde(default)]
        days: Vec<u8>,
    },
    Battery {
        #[serde(default)]
        id: String,
        under: u8,
    },
    /// An app uses the camera or the microphone.
    InUse { what: String },
    /// A plugin says so.
    Plugin { plugin: String, event: String },
    /// Only by hand.
    #[serde(other)]
    Never,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Condition {
    /// From one time to another, also over midnight.
    Time {
        from: String,
        to: String,
    },
    Days {
        days: Vec<u8>,
    },
    App {
        name: String,
        #[serde(default = "yes")]
        open: bool,
    },
    Device {
        #[serde(default)]
        id: String,
    },
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    /// The rule in words, for the list of what ran.
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub on: bool,
    pub when: Trigger,
    #[serde(default)]
    pub only: Vec<Condition>,
    #[serde(default)]
    pub then: Vec<DeckStep>,
    /// Take it back when it is over, like when the app closes.
    #[serde(default)]
    pub undo: bool,
    /// Scripts may run. Only this computer can say so.
    #[serde(default)]
    pub scripts: bool,
    /// Made with a preset, which shows it on its own page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub preset: String,
}

impl Rule {
    pub fn has_script(&self) -> bool {
        self.then.iter().any(|s| s.kind == "script")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Phone {
    pub battery: Option<u8>,
    pub charging: bool,
}

/// Everything rules can look at.
#[derive(Debug, Clone, PartialEq)]
pub struct World {
    pub at: DateTime<Local>,
    /// Names of the programs that run, in small letters.
    pub apps: Vec<String>,
    pub game: bool,
    /// The connected phones.
    pub phones: BTreeMap<String, Phone>,
    pub camera: bool,
    pub mic: bool,
}

/// `09:30` as minutes of the day.
pub fn minutes(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn day(at: &DateTime<Local>) -> u8 {
    at.weekday().number_from_monday() as u8
}

impl World {
    fn phone(&self, id: &str) -> bool {
        if id.is_empty() {
            !self.phones.is_empty()
        } else {
            self.phones.contains_key(id)
        }
    }

    fn low(&self, id: &str, under: u8) -> bool {
        self.phones
            .iter()
            .filter(|(p, _)| id.is_empty() || *p == id)
            .any(|(_, p)| !p.charging && p.battery.is_some_and(|b| b < under))
    }

    fn holds(&self, c: &Condition) -> bool {
        match c {
            Condition::Time { from, to } => {
                let now = self.at.hour() * 60 + self.at.minute();
                match (minutes(from), minutes(to)) {
                    (Some(a), Some(b)) if a <= b => (a..b).contains(&now),
                    (Some(a), Some(b)) => now >= a || now < b,
                    _ => false,
                }
            }
            Condition::Days { days } => days.contains(&day(&self.at)),
            Condition::App { name, open } => look::runs(&self.apps, name) == *open,
            Condition::Device { id } => self.phone(id),
            // A newer yfph wrote it. Doing something without knowing when would be wrong.
            Condition::Unknown => false,
        }
    }

    /// Whether the thing a rule waits for is so right now. `None` for things that only happen.
    fn state(&self, t: &Trigger) -> Option<bool> {
        Some(match t {
            Trigger::App { name, open } => look::runs(&self.apps, name) == *open,
            Trigger::Game => self.game,
            Trigger::Device { id, here } => self.phone(id) == *here,
            Trigger::Battery { id, under } => self.low(id, *under),
            Trigger::InUse { what } => {
                if what == "mic" {
                    self.mic
                } else {
                    self.camera
                }
            }
            Trigger::Time { at, days } => {
                let now = self.at.hour() * 60 + self.at.minute();
                minutes(at) == Some(now) && (days.is_empty() || days.contains(&day(&self.at)))
            }
            Trigger::Walk | Trigger::Tag { .. } | Trigger::Plugin { .. } | Trigger::Never => {
                return None
            }
        })
    }
}

/// Something that happened at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Happened {
    Walk,
    Tag(String),
    Plugin(String, String),
}

impl Happened {
    fn is(&self, t: &Trigger) -> bool {
        match (self, t) {
            (Self::Walk, Trigger::Walk) => true,
            (Self::Tag(a), Trigger::Tag { id, .. }) => a == id,
            (Self::Plugin(p, e), Trigger::Plugin { plugin, event }) => p == plugin && e == event,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Do {
    /// Run its steps.
    Start(String),
    /// Take back what it did.
    End(String),
    /// It would have run, but ran too often.
    TooOften(String),
}

#[derive(Default)]
struct Track {
    was: Option<bool>,
    ran: VecDeque<Instant>,
    /// Its steps run now.
    busy: bool,
    /// Nothing starts it before this.
    deaf: Option<Instant>,
    /// It ran for something that is still so.
    open: bool,
    warned: Option<Instant>,
}

/// Remembers what was, so that a rule starts when something becomes true and not while it is.
#[derive(Default)]
pub struct Rules {
    pub all: Vec<Rule>,
    track: HashMap<String, Track>,
}

impl Rules {
    pub fn new(all: Vec<Rule>) -> Self {
        Self {
            all,
            track: HashMap::new(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Rule> {
        self.all.iter().find(|r| r.id == id)
    }

    /// Adds or changes one. What it waits for counts from now on.
    pub fn put(&mut self, r: Rule) {
        self.track.remove(&r.id);
        match self.all.iter_mut().find(|x| x.id == r.id) {
            Some(x) => *x = r,
            None => self.all.push(r),
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.track.remove(id);
        self.all.retain(|r| r.id != id);
    }

    fn may(t: &mut Track, id: &str, now: Instant) -> Option<Do> {
        if t.busy || t.deaf.is_some_and(|d| now < d) {
            return None;
        }
        t.ran
            .retain(|at| now.duration_since(*at) < Duration::from_secs(60));
        if t.ran.len() >= MOST_A_MINUTE {
            let told = t
                .warned
                .is_some_and(|w| now.duration_since(w) < Duration::from_secs(60));
            if told {
                return None;
            }
            t.warned = Some(now);
            return Some(Do::TooOften(id.to_owned()));
        }
        t.ran.push_back(now);
        Some(Do::Start(id.to_owned()))
    }

    /// Looks at the world again.
    pub fn look(&mut self, w: &World, now: Instant) -> Vec<Do> {
        let mut out = Vec::new();
        for r in self.all.iter().filter(|r| r.on) {
            let Some(is) = w.state(&r.when) else { continue };
            let t = self.track.entry(r.id.clone()).or_default();
            // What was so before yfph started is not news. A time is.
            let was = t
                .was
                .replace(is)
                .unwrap_or(is && !matches!(r.when, Trigger::Time { .. }));
            if is && !was {
                if r.only.iter().all(|c| w.holds(c)) {
                    let d = Self::may(t, &r.id, now);
                    t.open = matches!(d, Some(Do::Start(_)));
                    out.extend(d);
                }
            } else if was && !is && std::mem::take(&mut t.open) && r.undo {
                out.push(Do::End(r.id.clone()));
            }
        }
        out
    }

    /// Something happened.
    pub fn hear(&mut self, h: &Happened, w: &World, now: Instant) -> Vec<Do> {
        let mut out = Vec::new();
        for r in self.all.iter().filter(|r| r.on && h.is(&r.when)) {
            if r.only.iter().all(|c| w.holds(c)) {
                let t = self.track.entry(r.id.clone()).or_default();
                out.extend(Self::may(t, &r.id, now));
            }
        }
        out
    }

    /// The steps of a rule start or end.
    pub fn busy(&mut self, id: &str, on: bool, now: Instant) {
        if let Some(t) = self.track.get_mut(id) {
            t.busy = on;
            t.deaf = (!on).then(|| now + OWN_ECHO);
        }
    }
}

/// The step that takes `s` back, or nothing where that has no meaning. `volume` is how loud the
/// computer was before.
pub fn inverse(s: &DeckStep, volume: Option<f32>) -> Option<DeckStep> {
    let get = |k: &str| s.args.get(k).and_then(|v| v.as_str()).unwrap_or_default();
    let make = |kind: &str, args: serde_json::Value| {
        Some(DeckStep {
            kind: kind.to_owned(),
            args: args.as_object().cloned().unwrap_or_else(JsonMap::new),
        })
    };
    match s.kind.as_str() {
        "yfph" => {
            let back = match get("do") {
                "start" => "stop",
                "stop" => "start",
                "mute_on" => "mute_off",
                "mute_off" => "mute_on",
                "camera_on" => "camera_off",
                "camera_off" => "camera_on",
                "quiet" => "quiet_off",
                "preset" => "stop_preset",
                _ => return None,
            };
            make("yfph", json!({ "do": back, "id": get("id") }))
        }
        "mixer" => {
            let muted = s
                .args
                .get("muted")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            make("mixer", json!({ "name": get("name"), "muted": !muted }))
        }
        "volume" => make("volume", json!({ "to": volume? })),
        "media" if get("k") == "pause" => make("media", json!({ "k": "resume" })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn world() -> World {
        World {
            // A Wednesday.
            at: Local.with_ymd_and_hms(2026, 12, 23, 10, 0, 0).unwrap(),
            apps: vec!["explorer".into()],
            game: false,
            phones: BTreeMap::new(),
            camera: false,
            mic: false,
        }
    }

    fn rule(when: serde_json::Value) -> Rule {
        serde_json::from_value(json!({ "id": "r", "when": when, "then": [
            { "kind": "yfph", "args": { "do": "start", "id": "camera" } }
        ]}))
        .unwrap()
    }

    fn start() -> Vec<Do> {
        vec![Do::Start("r".into())]
    }

    /// Runs a rule over two worlds and gives what it does at the second.
    fn turn(when: serde_json::Value, change: impl Fn(&mut World)) -> Vec<Do> {
        let mut rules = Rules::new(vec![rule(when)]);
        let now = Instant::now();
        let mut w = world();
        assert!(rules.look(&w, now).is_empty());
        change(&mut w);
        rules.look(&w, now)
    }

    #[test]
    fn every_trigger_starts_its_rule_once() {
        let zoom = |w: &mut World| w.apps.push("zoom.us".into());
        assert_eq!(
            turn(json!({ "kind": "app", "name": "Zoom" }), zoom),
            start()
        );
        assert_eq!(
            turn(json!({ "kind": "app", "name": "Slack" }), zoom),
            vec![]
        );
        assert_eq!(turn(json!({ "kind": "game" }), |w| w.game = true), start());
        let comes = |w: &mut World| {
            w.phones.insert("a".into(), Phone::default());
        };
        assert_eq!(turn(json!({ "kind": "device" }), comes), start());
        assert_eq!(turn(json!({ "kind": "device", "id": "b" }), comes), vec![]);
        assert_eq!(
            turn(json!({ "kind": "in_use", "what": "mic" }), |w| w.mic = true),
            start()
        );
        let at = |at: &str, days: &[u8]| json!({ "kind": "time", "at": at, "days": days });
        let later = |w: &mut World| w.at += chrono::Duration::minutes(5);
        assert_eq!(turn(at("10:05", &[]), later), start());
        assert_eq!(turn(at("10:05", &[3]), later), start());
        assert_eq!(turn(at("10:05", &[6, 7]), later), vec![]);
        let low = |charging: bool| {
            move |w: &mut World| {
                let p = Phone {
                    battery: Some(19),
                    charging,
                };
                w.phones.insert("a".into(), p);
            }
        };
        let battery = json!({ "kind": "battery", "under": 20 });
        assert_eq!(turn(battery.clone(), low(false)), start());
        assert_eq!(turn(battery, low(true)), vec![]);
    }

    #[test]
    fn an_app_that_closes_and_things_that_happen() {
        let mut rules = Rules::new(vec![
            rule(json!({ "kind": "app", "name": "Slack", "open": false })),
            Rule {
                id: "tag".into(),
                ..rule(json!({ "kind": "tag", "id": "desk" }))
            },
            Rule {
                id: "walk".into(),
                ..rule(json!({ "kind": "walk" }))
            },
            Rule {
                id: "off".into(),
                on: false,
                ..rule(json!({ "kind": "walk" }))
            },
            Rule {
                id: "new".into(),
                ..rule(json!({ "kind": "from_the_future" }))
            },
        ]);
        let now = Instant::now();
        let mut w = world();
        w.apps.push("slack".into());
        assert!(rules.look(&w, now).is_empty());
        w.apps.pop();
        assert_eq!(rules.look(&w, now), start());
        let tag = |s: &str| Happened::Tag(s.into());
        assert_eq!(
            rules.hear(&tag("desk"), &w, now),
            vec![Do::Start("tag".into())]
        );
        assert!(rules.hear(&tag("other"), &w, now).is_empty());
        assert_eq!(
            rules.hear(&Happened::Walk, &w, now),
            vec![Do::Start("walk".into())]
        );
    }

    #[test]
    fn it_keeps_to_only_if() {
        let mut r = rule(json!({ "kind": "game" }));
        let mut go = |only: serde_json::Value| {
            r.only = serde_json::from_value(only).unwrap();
            let mut rules = Rules::new(vec![r.clone()]);
            let mut w = world();
            rules.look(&w, Instant::now());
            w.game = true;
            rules.look(&w, Instant::now()).len()
        };
        let time = |a: &str, b: &str| json!([{ "kind": "time", "from": a, "to": b }]);
        assert_eq!(go(time("09:00", "18:00")), 1);
        assert_eq!(go(time("18:00", "09:00")), 0);
        assert_eq!(go(time("22:00", "11:00")), 1);
        assert_eq!(go(json!([{ "kind": "days", "days": [1, 2, 3, 4, 5] }])), 1);
        assert_eq!(go(json!([{ "kind": "days", "days": [6, 7] }])), 0);
        assert_eq!(go(json!([{ "kind": "app", "name": "Zoom" }])), 0);
        assert_eq!(
            go(json!([{ "kind": "app", "name": "Zoom", "open": false }])),
            1
        );
        assert_eq!(go(json!([{ "kind": "moon" }])), 0);
    }

    #[test]
    fn ten_times_a_minute_and_never_by_itself() {
        let mut rules = Rules::new(vec![rule(json!({ "kind": "walk" }))]);
        let (t0, w) = (Instant::now(), world());
        let mut starts = 0;
        let mut told = 0;
        for i in 0..30 {
            match rules
                .hear(&Happened::Walk, &w, t0 + Duration::from_secs(i))
                .first()
            {
                Some(Do::Start(_)) => starts += 1,
                Some(Do::TooOften(_)) => told += 1,
                _ => {}
            }
        }
        assert_eq!((starts, told), (10, 1));
        let later = t0 + Duration::from_secs(120);
        assert_eq!(rules.hear(&Happened::Walk, &w, later), start());
        // While its steps run, and just after, its own noise is not heard.
        rules.busy("r", true, later);
        assert!(rules.hear(&Happened::Walk, &w, later).is_empty());
        rules.busy("r", false, later);
        assert!(rules
            .hear(&Happened::Walk, &w, later + Duration::from_secs(1))
            .is_empty());
        assert_eq!(
            rules.hear(&Happened::Walk, &w, later + Duration::from_secs(5)),
            start()
        );
    }

    #[test]
    fn until_it_closes_takes_it_back() {
        let mut r = rule(json!({ "kind": "app", "name": "Zoom" }));
        r.undo = true;
        let mut rules = Rules::new(vec![r.clone()]);
        let mut w = world();
        let now = Instant::now();
        rules.look(&w, now);
        w.apps.push("zoom".into());
        assert_eq!(rules.look(&w, now), start());
        assert!(rules.look(&w, now).is_empty());
        w.apps.pop();
        assert_eq!(rules.look(&w, now), vec![Do::End("r".into())]);

        let back = |kind: &str, args: serde_json::Value| {
            let s = serde_json::from_value(json!({ "kind": kind, "args": args })).unwrap();
            inverse(&s, Some(0.4)).map(|s| json!(s))
        };
        let step = |kind: &str, args: serde_json::Value| Some(json!({"kind": kind, "args": args}));
        assert_eq!(
            back("yfph", json!({ "do": "start", "id": "camera" })),
            step("yfph", json!({ "do": "stop", "id": "camera" }))
        );
        assert_eq!(
            back("mixer", json!({ "name": "Slack", "muted": true })),
            step("mixer", json!({ "name": "Slack", "muted": false }))
        );
        assert!(back("volume", json!({ "to": 0.1 })).is_some());
        assert_eq!(back("keys", json!({ "codes": [4] })), None);
    }
}

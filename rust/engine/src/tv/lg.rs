//! LG TVs with webOS.

use std::net::IpAddr;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::net::answers;
use super::ws::Ws;
use super::{App, Did, Key, Remote, Trouble, Volume};

const SAFE: u16 = 3001;
const PLAIN: u16 = 3000;

const MAY: [&str; 14] = [
    "LAUNCH",
    "CLOSE",
    "CONTROL_AUDIO",
    "CONTROL_DISPLAY",
    "CONTROL_INPUT_MEDIA_PLAYBACK",
    "CONTROL_INPUT_TEXT",
    "CONTROL_INPUT_TV",
    "CONTROL_MOUSE_AND_KEYBOARD",
    "CONTROL_POWER",
    "READ_APP_STATUS",
    "READ_INSTALLED_APPS",
    "READ_POWER_STATE",
    "READ_RUNNING_APPS",
    "READ_INPUT_DEVICE_LIST",
];

pub struct Lg {
    ip: IpAddr,
    ws: Ws,
    /// Keys have a socket of their own.
    keys: Option<Ws>,
    key: Option<String>,
    ready: bool,
    next: u64,
    apps: Option<Vec<App>>,
    volume: Option<Volume>,
    asked: Instant,
    plays: bool,
}

impl Lg {
    pub fn open(ip: IpAddr, key: Option<String>) -> Did<Self> {
        // Newer ones only take the safe way, older ones only the other.
        let ws = if answers(ip, SAFE) {
            Ws::open(ip, SAFE, true, "/").or_else(|_| Ws::open(ip, PLAIN, false, "/"))?
        } else {
            Ws::open(ip, PLAIN, false, "/")?
        };
        Self::over(ip, ws, key)
    }

    pub fn over(ip: IpAddr, ws: Ws, key: Option<String>) -> Did<Self> {
        let mut me = Self {
            ip,
            ws,
            keys: None,
            key,
            ready: false,
            next: 0,
            apps: None,
            volume: None,
            asked: Instant::now(),
            plays: true,
        };
        let mut about = json!({
            "forcePairing": false,
            "pairingType": "PROMPT",
            "manifest": { "manifestVersion": 1, "appVersion": "1.0", "permissions": MAY },
        });
        if let Some(k) = &me.key {
            about["client-key"] = json!(k);
        }
        me.ws
            .send(&json!({ "type": "register", "id": "register", "payload": about }))?;
        for _ in 0..4 {
            if !me.ready {
                me.hear(Duration::from_millis(400))?;
            }
        }
        Ok(me)
    }

    fn hear(&mut self, wait: Duration) -> Did<Option<Value>> {
        let Some(v) = self.ws.receive(wait)? else {
            return Ok(None);
        };
        if v["id"] == "register" {
            match v["type"].as_str().unwrap_or_default() {
                "registered" => {
                    if let Some(k) = v["payload"]["client-key"].as_str() {
                        self.key = Some(k.to_owned());
                    }
                    self.ready = true;
                }
                "error" => return Err(Trouble::no("The TV does not allow yfph. Try again.")),
                _ => {}
            }
        }
        Ok(Some(v))
    }

    fn ask(&mut self, what: &str, with: Value) -> Did<Value> {
        if !self.ready {
            return Err(Trouble::Allow);
        }
        self.next += 1;
        let id = format!("q{}", self.next);
        self.ws.send(&json!({
            "type": "request", "id": id, "uri": format!("ssap://{what}"), "payload": with,
        }))?;
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until {
            let Some(v) = self.hear(Duration::from_millis(300))? else {
                continue;
            };
            if v["id"] == id.as_str() {
                let fine = v["type"] != "error" && v["payload"]["returnValue"] != false;
                return if fine {
                    Ok(v["payload"].clone())
                } else {
                    log::debug!("lg {what}: {}", v["error"]);
                    Err(Trouble::no("The TV did not do that."))
                };
            }
        }
        Err(Trouble::Off)
    }

    fn button(&mut self, name: &str) -> Did {
        let line = format!("type:button\nname:{name}\n\n");
        if let Some(k) = &mut self.keys {
            if k.send_text(line.clone()).is_ok() {
                return Ok(());
            }
        }
        let got = self.ask(
            "com.webos.service.networkinput/getPointerInputSocket",
            json!({}),
        )?;
        let path = got["socketPath"].as_str().unwrap_or_default();
        let (safe, rest) = match path.split_once("://") {
            Some(("wss", r)) => (true, r),
            Some((_, r)) => (false, r),
            None => return Err(Trouble::no("The TV did not do that.")),
        };
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let port = host.rsplit(':').next().and_then(|p| p.parse().ok());
        // The address in it is sometimes a name that only the TV knows.
        let mut ws = Ws::open(
            self.ip,
            port.unwrap_or(if safe { SAFE } else { PLAIN }),
            safe,
            &format!("/{path}"),
        )?;
        ws.send_text(line)?;
        self.keys = Some(ws);
        Ok(())
    }

    fn look_at_volume(&mut self) {
        let Ok(v) = self.ask("audio/getVolume", json!({})) else {
            return;
        };
        // It moved in a newer version.
        let s = if v["volumeStatus"].is_object() {
            &v["volumeStatus"]
        } else {
            &v
        };
        let muted = s["muteStatus"].as_bool().or(v["muted"].as_bool());
        self.volume = s["volume"].as_f64().map(|n| Volume {
            level: n as f32 / 100.0,
            muted: muted.unwrap_or(false),
        });
    }
}

impl Remote for Lg {
    fn key(&mut self, k: Key) -> Did {
        let name = match k {
            Key::Up => "UP",
            Key::Down => "DOWN",
            Key::Left => "LEFT",
            Key::Right => "RIGHT",
            Key::Ok => "ENTER",
            Key::Back => "BACK",
            Key::Home => "HOME",
            Key::Play => {
                self.plays = !self.plays;
                if self.plays {
                    "PLAY"
                } else {
                    "PAUSE"
                }
            }
            Key::Rewind => "REWIND",
            Key::Forward => "FASTFORWARD",
            Key::Previous => "GOTOPREV",
            Key::Next => "GOTONEXT",
            Key::VolumeUp => "VOLUMEUP",
            Key::VolumeDown => "VOLUMEDOWN",
            Key::Mute => "MUTE",
            Key::Power => return self.ask("system/turnOff", json!({})).map(|_| ()),
            Key::Erase => {
                let one = json!({ "count": 1 });
                let what = "com.webos.service.ime/deleteCharacters";
                return self.ask(what, one).map(|_| ());
            }
            Key::Enter => {
                let what = "com.webos.service.ime/sendEnterKey";
                return self.ask(what, json!({})).map(|_| ());
            }
        };
        self.button(name)
    }

    fn text(&mut self, s: &str) -> Did {
        self.ask(
            "com.webos.service.ime/insertText",
            json!({ "text": s, "replace": 0 }),
        )
        .map(|_| ())
    }

    fn apps(&mut self) -> Vec<App> {
        if self.apps.is_none() && self.ready {
            let got = self.ask("com.webos.applicationManager/listLaunchPoints", json!({}));
            let all = got.ok().and_then(|v| v["launchPoints"].as_array().cloned());
            let mut apps: Vec<App> = all
                .unwrap_or_default()
                .iter()
                .filter_map(|a| {
                    Some(App {
                        id: a["id"].as_str()?.to_owned(),
                        name: a["title"].as_str()?.to_owned(),
                    })
                })
                .collect();
            apps.sort_by_cached_key(|a| a.name.to_lowercase());
            self.apps = Some(apps);
        }
        self.apps.clone().unwrap_or_default()
    }

    fn launch(&mut self, id: &str) -> Did {
        self.ask("system.launcher/launch", json!({ "id": id }))
            .map(|_| ())
    }

    fn volume(&mut self) -> Option<Volume> {
        self.volume
    }

    fn set_volume(&mut self, v: f32) -> Option<Did> {
        let to = (v.clamp(0.0, 1.0) * 100.0).round() as u32;
        Some(
            self.ask("audio/setVolume", json!({ "volume": to }))
                .map(|_| ()),
        )
    }

    fn tick(&mut self) -> Did {
        while self.hear(Duration::from_millis(5))?.is_some() {}
        if !self.ready {
            return Err(Trouble::Allow);
        }
        if self.volume.is_none() || self.asked.elapsed() > Duration::from_secs(4) {
            self.asked = Instant::now();
            self.look_at_volume();
        }
        Ok(())
    }

    fn secret(&self) -> Option<String> {
        self.key.clone()
    }
}

//! Samsung TVs from 2016 on.

use std::net::IpAddr;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

use super::net::{answers, http, quoted};
use super::ws::Ws;
use super::{App, Did, Key, Remote, Trouble};

const SAFE: u16 = 8002;
const PLAIN: u16 = 8001;

/// For TVs that no longer tell which apps they have.
const APPS: [(&str, &str); 7] = [
    ("3201907018807", "Netflix"),
    ("111299001912", "YouTube"),
    ("3201910019365", "Prime Video"),
    ("3201901017640", "Disney+"),
    ("3201807016597", "Apple TV"),
    ("3201606009684", "Spotify"),
    ("3201512006963", "Plex"),
];

pub struct Samsung {
    ip: IpAddr,
    ws: Ws,
    token: Option<String>,
    /// The person has allowed it on the TV.
    ready: bool,
    apps: Vec<App>,
    plays: bool,
    web: u16,
}

impl Samsung {
    pub fn open(ip: IpAddr, name: &str, token: Option<String>) -> Did<Self> {
        let safe = answers(ip, SAFE);
        Self::on(
            ip,
            if safe { SAFE } else { PLAIN },
            safe,
            PLAIN,
            name,
            token,
        )
    }

    pub fn on(
        ip: IpAddr,
        port: u16,
        safe: bool,
        web: u16,
        name: &str,
        token: Option<String>,
    ) -> Did<Self> {
        let mut path = format!(
            "/api/v2/channels/samsung.remote.control?name={}",
            quoted(&STANDARD.encode(name))
        );
        if let Some(t) = token.as_ref().filter(|_| safe) {
            path.push_str(&format!("&token={}", quoted(t)));
        }
        let mut me = Self {
            ip,
            ws: Ws::open(ip, port, safe, &path)?,
            token,
            ready: false,
            apps: Vec::new(),
            plays: true,
            web,
        };
        // A TV that knows this computer answers at once.
        for _ in 0..4 {
            if !me.ready {
                me.hear(Duration::from_millis(400))?;
            }
        }
        Ok(me)
    }

    fn hear(&mut self, wait: Duration) -> Did<bool> {
        let Some(v) = self.ws.receive(wait)? else {
            return Ok(false);
        };
        match v["event"].as_str().unwrap_or_default() {
            "ms.channel.connect" => {
                let token = &v["data"]["token"];
                if let Some(t) = token.as_str() {
                    self.token = Some(t.to_owned());
                } else if token.is_number() {
                    self.token = Some(token.to_string());
                }
                self.ready = true;
                self.emit(json!({ "event": "ed.installedApp.get", "to": "host" }))?;
            }
            "ms.channel.unauthorized" => {
                return Err(Trouble::no(
                    "The TV does not allow yfph. On it open Settings, General, External device \
                     manager, Device connection manager, Device list, and allow yfph.",
                ))
            }
            "ms.channel.timeOut" => {
                return Err(Trouble::no("Nobody pressed Allow on the TV. Try again."))
            }
            "ed.installedApp.get" => {
                let all = v["data"]["data"].as_array().cloned().unwrap_or_default();
                let text = |a: &Value, k: &str| a[k].as_str().map(str::to_owned);
                self.apps = all
                    .iter()
                    .filter_map(|a| {
                        Some(App {
                            id: text(a, "appId")?,
                            name: text(a, "name")?,
                        })
                    })
                    .collect();
                self.apps.sort_by_cached_key(|a| a.name.to_lowercase());
            }
            _ => {}
        }
        Ok(true)
    }

    fn emit(&mut self, params: Value) -> Did {
        self.ws
            .send(&json!({ "method": "ms.channel.emit", "params": params }))
    }

    fn control(&mut self, params: Value) -> Did {
        if !self.ready {
            return Err(Trouble::Allow);
        }
        self.ws
            .send(&json!({ "method": "ms.remote.control", "params": params }))
    }
}

#[cfg(test)]
impl Samsung {
    /// Says something to the made-up TV of the tests.
    pub fn nudge(&mut self) {
        let _ = self.ws.send(&json!({ "allow": true }));
    }
}

impl Remote for Samsung {
    fn key(&mut self, k: Key) -> Did {
        let name = match k {
            Key::Up => "KEY_UP",
            Key::Down => "KEY_DOWN",
            Key::Left => "KEY_LEFT",
            Key::Right => "KEY_RIGHT",
            Key::Ok | Key::Enter => "KEY_ENTER",
            Key::Back => "KEY_RETURN",
            Key::Home => "KEY_HOME",
            Key::Play => {
                self.plays = !self.plays;
                if self.plays {
                    "KEY_PLAY"
                } else {
                    "KEY_PAUSE"
                }
            }
            Key::Rewind | Key::Previous => "KEY_REWIND",
            Key::Forward | Key::Next => "KEY_FF",
            Key::VolumeUp => "KEY_VOLUP",
            Key::VolumeDown => "KEY_VOLDOWN",
            Key::Mute => "KEY_MUTE",
            Key::Power => "KEY_POWER",
            // There is no such key, but the whole field can be emptied.
            Key::Erase => return self.text(""),
        };
        self.control(json!({
            "Cmd": "Click", "DataOfCmd": name, "Option": "false", "TypeOfRemote": "SendRemoteKey",
        }))
    }

    /// The TV replaces the whole field.
    fn text(&mut self, s: &str) -> Did {
        self.control(json!({
            "Cmd": STANDARD.encode(s), "DataOfCmd": "base64", "TypeOfRemote": "SendInputString",
        }))
    }

    fn apps(&mut self) -> Vec<App> {
        if !self.apps.is_empty() {
            return self.apps.clone();
        }
        let app = |(id, name): (&str, &str)| App {
            id: id.to_owned(),
            name: name.to_owned(),
        };
        APPS.map(app).to_vec()
    }

    fn launch(&mut self, id: &str) -> Did {
        let url = format!(
            "http://{}:{}/api/v2/applications/{}",
            self.ip,
            self.web,
            quoted(id)
        );
        match http("POST", &url, &[], "")?.status {
            200..=299 => Ok(()),
            404 => Err(Trouble::no("That app is not on the TV.")),
            _ => Err(Trouble::no("The TV did not open that app.")),
        }
    }

    fn tick(&mut self) -> Did {
        while self.hear(Duration::from_millis(5))? {}
        if self.ready {
            Ok(())
        } else {
            Err(Trouble::Allow)
        }
    }

    fn secret(&self) -> Option<String> {
        self.token.clone()
    }
}

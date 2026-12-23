//! Roku sticks and TVs: small web requests to port 8060.

use std::net::IpAddr;

use super::net::{http, plain, quoted, tag};
use super::{App, Did, Key, Media, Player, Remote, Trouble, Volume};

pub struct Roku {
    at: String,
}

/// The app that shows what other devices send.
const SHOW: &str = "15985";

impl Roku {
    pub fn open(ip: IpAddr) -> Did<Self> {
        let me = Self::at(format!("http://{ip}:8060"));
        me.ask("GET", "/query/device-info")?;
        Ok(me)
    }

    pub fn at(at: String) -> Self {
        Self { at }
    }

    fn ask(&self, method: &str, path: &str) -> Did<String> {
        let got = http(method, &format!("{}{path}", self.at), &[], "")?;
        match got.status {
            200..=299 => Ok(got.body),
            401 | 403 => Err(Trouble::no(
                "The Roku allows no other remotes. On it open Settings, System, Advanced system \
                 settings, Control by mobile apps, and choose Enabled.",
            )),
            _ => Err(Trouble::no("The Roku did not do that.")),
        }
    }

    fn press(&self, name: &str) -> Did {
        self.ask("POST", &format!("/keypress/{name}")).map(|_| ())
    }

    fn is_on(&self) -> bool {
        self.ask("GET", "/query/device-info")
            .ok()
            .and_then(|x| tag(&x, "power-mode"))
            .is_none_or(|m| m == "PowerOn")
    }
}

impl Remote for Roku {
    fn key(&mut self, k: Key) -> Did {
        self.press(match k {
            Key::Up => "Up",
            Key::Down => "Down",
            Key::Left => "Left",
            Key::Right => "Right",
            Key::Ok => "Select",
            Key::Back => "Back",
            Key::Home => "Home",
            Key::Play => "Play",
            Key::Rewind => "Rev",
            Key::Forward | Key::Next => "Fwd",
            Key::Previous => "InstantReplay",
            Key::VolumeUp => "VolumeUp",
            Key::VolumeDown => "VolumeDown",
            Key::Mute => "VolumeMute",
            Key::Power => {
                if self.is_on() {
                    "PowerOff"
                } else {
                    "PowerOn"
                }
            }
            Key::Erase => "Backspace",
            Key::Enter => "Enter",
        })
    }

    fn text(&mut self, s: &str) -> Did {
        for c in s.chars() {
            self.press(&format!("Lit_{}", quoted(&c.to_string())))?;
        }
        Ok(())
    }

    fn apps(&mut self) -> Vec<App> {
        let xml = self.ask("GET", "/query/apps").unwrap_or_default();
        xml.split("<app ")
            .skip(1)
            .filter_map(|a| {
                let id = a.split("id=\"").nth(1)?.split('"').next()?;
                let name = a.split_once('>')?.1.split("</app>").next()?;
                // Inputs of the TV are in the list as well, and they work the same way.
                Some(App {
                    id: id.to_owned(),
                    name: plain(name),
                })
            })
            .collect()
    }

    fn launch(&mut self, id: &str) -> Did {
        self.ask("POST", &format!("/launch/{}", quoted(id)))
            .map(|_| ())
    }
}

impl Player for Roku {
    fn show(&mut self, m: &Media) -> Did {
        let photo = m.mime.starts_with("image/");
        let kind = match m.mime.as_str() {
            _ if photo => "",
            "application/x-mpegurl" => "&videoFormat=hls",
            "video/x-matroska" => "&videoFormat=mkv",
            _ => "&videoFormat=mp4",
        };
        let (t, name) = if photo {
            ("p", "")
        } else {
            ("v", "&videoName=")
        };
        let title = if photo {
            String::new()
        } else {
            quoted(&m.title)
        };
        let path = format!(
            "/input/{SHOW}?t={t}&u={}{name}{title}{kind}",
            quoted(&m.url)
        );
        self.ask("POST", &path).map(|_| ())
    }

    fn play(&mut self, _: bool) -> Did {
        self.press("Play")
    }

    fn stop(&mut self) -> Did {
        self.press("Home")
    }

    fn jump(&mut self, secs: f64) -> Did {
        self.press(if secs < 0.0 { "Rev" } else { "Fwd" })
    }

    fn volume(&mut self) -> Option<Volume> {
        None
    }

    fn set_volume(&mut self, _: f32) -> Did {
        Err(Trouble::no("A Roku only knows louder and quieter."))
    }

    fn wants_parts(&self) -> bool {
        true
    }
}

//! Chromecast and everything with "Cast built in".

use std::io::{Read, Write};
use std::net::IpAddr;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::net::{just_waits, tls, Tls};
use super::proto::Msg;
use super::{Did, Media, Player, Trouble, Volume};

/// The app on every device that plays an address.
const PLAYER: &str = "CC1AD845";
const CONNECTION: &str = "urn:x-cast:com.google.cast.tp.connection";
const BEAT: &str = "urn:x-cast:com.google.cast.tp.heartbeat";
const RECEIVER: &str = "urn:x-cast:com.google.cast.receiver";
const MEDIA: &str = "urn:x-cast:com.google.cast.media";
const DEVICE: &str = "receiver-0";

pub trait Wire: Read + Write + Send {
    /// How long a read waits.
    fn patience(&mut self, d: Duration);
}

impl Wire for Tls {
    fn patience(&mut self, d: Duration) {
        let _ = self.sock.set_read_timeout(Some(d));
    }
}

pub struct Cast {
    wire: Box<dyn Wire>,
    buf: Vec<u8>,
    next: u64,
    /// The running player: its session and its address.
    app: Option<(String, String)>,
    media: Option<u64>,
    at: f64,
    volume: Option<Volume>,
    beat: Instant,
    heard: Instant,
}

impl Cast {
    pub fn open(ip: IpAddr, port: u16) -> Did<Self> {
        Self::over(Box::new(tls(ip, port, None)?))
    }

    pub fn over(wire: Box<dyn Wire>) -> Did<Self> {
        let mut me = Self {
            wire,
            buf: Vec::new(),
            next: 1,
            app: None,
            media: None,
            at: 0.0,
            volume: None,
            beat: Instant::now(),
            heard: Instant::now(),
        };
        me.send(DEVICE, CONNECTION, &json!({ "type": "CONNECT" }))?;
        me.ask(DEVICE, RECEIVER, json!({ "type": "GET_STATUS" }))?;
        Ok(me)
    }

    fn send(&mut self, to: &str, topic: &str, v: &Value) -> Did {
        let m = Msg::new()
            .n(1, 0)
            .b(2, "yfph")
            .b(3, to)
            .b(4, topic)
            .n(5, 0)
            .b(6, v.to_string())
            .bytes();
        let mut out = (m.len() as u32).to_be_bytes().to_vec();
        out.extend(m);
        self.wire.write_all(&out).map_err(|_| Trouble::Off)?;
        self.wire.flush().map_err(|_| Trouble::Off)
    }

    /// One message, or `None` when none came in time.
    fn receive(&mut self, wait: Duration) -> Did<Option<Value>> {
        let until = Instant::now() + wait;
        loop {
            if let Some(size) = self.buf.first_chunk::<4>() {
                let n = u32::from_be_bytes(*size) as usize;
                if n > 1024 * 1024 {
                    return Err(Trouble::Off);
                }
                if let Some(body) = self.buf.get(4..4 + n) {
                    let m = Msg::read(body).unwrap_or_default();
                    self.buf.drain(..4 + n);
                    self.heard = Instant::now();
                    let from = m.text(2);
                    let v: Value = serde_json::from_str(&m.text(6)).unwrap_or_default();
                    if self.look(&from, &m.text(4), &v)? {
                        return Ok(Some(v));
                    }
                    continue;
                }
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.wire.patience(left.max(Duration::from_millis(1)));
            let mut part = [0u8; 4_096];
            match self.wire.read(&mut part) {
                Ok(0) => return Err(Trouble::Off),
                Ok(n) => self.buf.extend(&part[..n]),
                Err(e) if just_waits(&e) => {}
                Err(_) => return Err(Trouble::Off),
            }
        }
    }

    /// Learns from a message. False when nobody has to wait for it.
    fn look(&mut self, from: &str, topic: &str, v: &Value) -> Did<bool> {
        match (topic, v["type"].as_str().unwrap_or_default()) {
            (BEAT, "PING") => {
                self.send(from, BEAT, &json!({ "type": "PONG" }))?;
                return Ok(false);
            }
            (BEAT, _) => return Ok(false),
            (CONNECTION, "CLOSE") => {
                self.app = None;
                self.media = None;
            }
            (RECEIVER, "RECEIVER_STATUS") => {
                let s = &v["status"];
                if let Some(level) = s["volume"]["level"].as_f64() {
                    self.volume = Some(Volume {
                        level: level as f32,
                        muted: s["volume"]["muted"].as_bool().unwrap_or(false),
                    });
                }
                let ours = s["applications"]
                    .as_array()
                    .and_then(|a| a.iter().find(|a| a["appId"] == PLAYER));
                let id = |k: &str| ours.and_then(|a| a[k].as_str()).map(str::to_owned);
                let app = id("sessionId").zip(id("transportId"));
                if app != self.app {
                    self.media = None;
                    self.app = app;
                }
            }
            (MEDIA, "MEDIA_STATUS") => {
                let s = &v["status"][0];
                self.media = s["mediaSessionId"].as_u64().or(self.media);
                self.at = s["currentTime"].as_f64().unwrap_or(self.at);
                if s["playerState"] == "IDLE" && s["idleReason"].is_string() {
                    self.media = None;
                }
            }
            _ => {}
        }
        Ok(true)
    }

    /// Asks and waits for the answer.
    fn ask(&mut self, to: &str, topic: &str, mut v: Value) -> Did<Value> {
        let id = self.next;
        self.next += 1;
        v["requestId"] = json!(id);
        self.send(to, topic, &v)?;
        let until = Instant::now() + Duration::from_secs(12);
        while Instant::now() < until {
            if let Some(got) = self.receive(Duration::from_millis(500))? {
                if got["requestId"] == id {
                    return match got["type"].as_str() {
                        Some("LOAD_FAILED" | "LOAD_CANCELLED") => {
                            Err(Trouble::no("The TV cannot show this kind of file."))
                        }
                        Some("LAUNCH_ERROR" | "INVALID_REQUEST" | "INVALID_PLAYER_STATE") => {
                            Err(Trouble::no("The TV did not do that."))
                        }
                        _ => Ok(got),
                    };
                }
            }
        }
        Err(Trouble::Off)
    }

    fn ask_media(&mut self, mut v: Value) -> Did {
        let (Some((_, to)), Some(m)) = (self.app.clone(), self.media) else {
            return Err(Trouble::no("Nothing of yfph is on the TV."));
        };
        v["mediaSessionId"] = json!(m);
        self.ask(&to, MEDIA, v).map(|_| ())
    }
}

impl Player for Cast {
    fn show(&mut self, m: &Media) -> Did {
        if self.app.is_none() {
            self.ask(
                DEVICE,
                RECEIVER,
                json!({ "type": "LAUNCH", "appId": PLAYER }),
            )?;
            // The first answer can come before the player is there.
            let until = Instant::now() + Duration::from_secs(10);
            while self.app.is_none() && Instant::now() < until {
                self.receive(Duration::from_millis(300))?;
            }
        }
        let Some((_, to)) = self.app.clone() else {
            return Err(Trouble::no("The TV did not open its player."));
        };
        self.send(&to, CONNECTION, &json!({ "type": "CONNECT" }))?;
        let photo = m.mime.starts_with("image/");
        let mut media = json!({
            "contentId": m.url,
            "contentType": m.mime,
            "streamType": if m.live { "LIVE" } else if photo { "NONE" } else { "BUFFERED" },
            "metadata": { "metadataType": if photo { 4 } else { 0 }, "title": m.title },
        });
        if m.live {
            media["hlsSegmentFormat"] = json!("ts");
            media["hlsVideoSegmentFormat"] = json!("mpeg2_ts");
        }
        self.ask(
            &to,
            MEDIA,
            json!({ "type": "LOAD", "media": media, "autoplay": true }),
        )
        .map(|_| ())
    }

    fn play(&mut self, on: bool) -> Did {
        self.ask_media(json!({ "type": if on { "PLAY" } else { "PAUSE" } }))
    }

    fn stop(&mut self) -> Did {
        let Some((session, _)) = self.app.clone() else {
            return Ok(());
        };
        self.ask(
            DEVICE,
            RECEIVER,
            json!({ "type": "STOP", "sessionId": session }),
        )
        .map(|_| ())
    }

    fn jump(&mut self, secs: f64) -> Did {
        self.ask_media(json!({ "type": "GET_STATUS" }))?;
        let to = (self.at + secs).max(0.0);
        self.ask_media(json!({ "type": "SEEK", "currentTime": to }))
    }

    fn volume(&mut self) -> Option<Volume> {
        self.volume
    }

    fn set_volume(&mut self, v: f32) -> Did {
        let level = v.clamp(0.0, 1.0);
        let volume = json!({ "level": level, "muted": false });
        self.ask(
            DEVICE,
            RECEIVER,
            json!({ "type": "SET_VOLUME", "volume": volume }),
        )
        .map(|_| ())
    }

    fn wants_parts(&self) -> bool {
        true
    }

    fn tick(&mut self) -> Did {
        while self.receive(Duration::from_millis(5))?.is_some() {}
        if self.beat.elapsed() > Duration::from_secs(5) {
            self.beat = Instant::now();
            self.send(DEVICE, BEAT, &json!({ "type": "PING" }))?;
        }
        if self.heard.elapsed() > Duration::from_secs(16) {
            return Err(Trouble::Off);
        }
        Ok(())
    }
}

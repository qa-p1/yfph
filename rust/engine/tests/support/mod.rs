//! A phone without a phone: the real phone core, with a made-up camera and microphone.
#![allow(dead_code)]

pub mod desk;

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc;
use yfph_bridge::session::{BridgeSession, EventSink};
use yfph_core::message::Message;
use yfph_engine::gamepad::PadState;
use yfph_engine::media::codec::VideoContent;
use yfph_engine::media::peer::PeerOptions;
use yfph_engine::media::rtc::{Frame, Handlers, Receiver, SendPlan, Sender, Shot, SoundSender};

struct Sink(mpsc::UnboundedSender<Value>);

impl EventSink for Sink {
    fn emit(&self, json: String) -> bool {
        serde_json::from_str(&json).is_ok_and(|v| self.0.send(v).is_ok())
    }
}

#[derive(Default)]
pub struct Seen {
    pub state: Value,
    /// Everything the app was told to do with its hardware, like `start camera`.
    pub local: Vec<String>,
    pub events: Vec<Value>,
    pub levels: usize,
    /// Samples heard from the computer.
    pub heard: usize,
    pub loudest: f32,
    /// The newest picture of each stream from the computer.
    pub watching: HashMap<String, tokio::sync::watch::Receiver<Option<Shot>>>,
}

type Streams = Arc<Mutex<HashMap<String, Arc<Sender>>>>;

pub struct FakePhone {
    pub core: Arc<BridgeSession>,
    pub seen: Arc<Mutex<Seen>>,
    streams: Streams,
    stop: Arc<AtomicBool>,
    pub size: Arc<Mutex<(u32, u32)>>,
    /// What the camera sees, in place of moving colour.
    pub photo: Arc<Mutex<Option<Frame>>>,
}

pub fn here() -> PeerOptions {
    PeerOptions {
        loopback: true,
        cable: None,
    }
}

/// A picture with moving colour, so that a person can see that it lives.
pub fn picture(w: u32, h: u32, n: u64) -> Frame {
    let mut f = Frame::new_blank(w, h, n);
    let (wu, hu) = (w as usize, h as usize);
    for (y, row) in f.y.chunks_mut(wu).enumerate() {
        for (x, p) in row.iter_mut().enumerate() {
            *p = 60 + ((x * 90 / wu) + (y * 60 / hu)) as u8;
        }
    }
    let bx = (n as usize * 9) % (wu - wu / 6);
    for y in hu / 3..hu / 3 + hu / 6 {
        f.y[y * wu + bx..y * wu + bx + wu / 6].fill(225);
    }
    let shift = (n % 120) as u8;
    f.u.fill(100 + shift / 4);
    f.v.fill(150 - shift / 4);
    f
}

impl FakePhone {
    pub fn start(dir: &Path, name: &str) -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let cfg = json!({
            "dir": dir.to_string_lossy(), "id": name, "name": name, "kind": "android",
            "can": ["camera", "mic", "pc_sound", "gamepad", "touchpad", "screen", "remote", "draw", "wall", "phone_screen", "scan", "watch", "avatar", "keyboard"]
        });
        let core = Arc::new(
            BridgeSession::start(&cfg.to_string(), Arc::new(Sink(tx))).expect("phone core"),
        );
        let me = Self {
            core: Arc::clone(&core),
            seen: Arc::default(),
            streams: Arc::default(),
            stop: Arc::default(),
            size: Arc::new(Mutex::new((1280, 720))),
            photo: Arc::default(),
        };
        let photo = Arc::clone(&me.photo);
        let (seen, streams, stop, size) = (
            Arc::clone(&me.seen),
            Arc::clone(&me.streams),
            Arc::clone(&me.stop),
            Arc::clone(&me.size),
        );
        tokio::spawn(async move {
            let mut ears: HashMap<String, Receiver> = HashMap::new();
            while let Some(v) = rx.recv().await {
                if let Some(s) = v.get("state") {
                    seen.lock().unwrap().state = s.clone();
                } else if v.get("levels").is_some() {
                    seen.lock().unwrap().levels += 1;
                } else if let Some(l) = v.get("local") {
                    let (what, role) = (l["do"].as_str().unwrap(), l["role"].as_str().unwrap());
                    let pc = l["device_id"].as_str().unwrap().to_owned();
                    seen.lock().unwrap().local.push(format!("{what} {role}"));
                    match what {
                        "start" => {
                            open(&core, &pc, role, &streams, &stop, &size, &photo).await;
                            let done = json!({"role_result": {"device_id": pc, "role": role, "run": "on"}});
                            core.send(&done.to_string()).unwrap();
                        }
                        "stop" => {
                            streams.lock().unwrap().remove(stream_of(role));
                            if role == "pc_sound" {
                                ears.clear();
                            }
                        }
                        _ => {}
                    }
                } else if let Some(e) = v.get("event") {
                    let Ok(m) = serde_json::from_value::<Message>(e["msg"].clone()) else {
                        seen.lock().unwrap().events.push(e.clone());
                        continue;
                    };
                    let pc = e["device_id"].as_str().unwrap_or_default().to_owned();
                    if let Message::RtcOffer { s, sdp } = &m {
                        let ear = Arc::clone(&seen);
                        let handlers = Handlers {
                            sound: Some(Box::new(move |pcm: &[f32]| {
                                let mut g = ear.lock().unwrap();
                                g.heard += pcm.len();
                                g.loudest = pcm.iter().fold(g.loudest, |m, v| m.max(v.abs()));
                            })),
                            stereo: true,
                            ..Default::default()
                        };
                        let out = signals(&core, &pc);
                        let r = Receiver::start(s, sdp, out, here(), handlers)
                            .await
                            .unwrap();
                        seen.lock().unwrap().watching.insert(s.clone(), r.video());
                        ears.insert(s.clone(), r);
                        continue;
                    }
                    let s = match &m {
                        Message::RtcAnswer { s, .. }
                        | Message::RtcIce { s, .. }
                        | Message::RtcClose { s, .. } => s.clone(),
                        _ => continue,
                    };
                    if let Some(to) = streams.lock().unwrap().get(&s) {
                        to.on_message(m);
                    } else if let Some(r) = ears.get(&s) {
                        r.on_message(m);
                    }
                }
            }
        });
        me
    }

    /// Runs a command like the app does. Never call it from the async threads directly.
    pub async fn run(&self, cmd: Value) -> Result<(), String> {
        let core = Arc::clone(&self.core);
        tokio::task::spawn_blocking(move || core.send(&cmd.to_string()))
            .await
            .unwrap()
    }

    pub async fn role(&self, tag: &str, role: &str, settings: Value) {
        let me = self.seen.lock().unwrap().state["me"]["id"].clone();
        self.run(json!({"t": tag, "phone_id": me, "role": role, "settings": settings}))
            .await
            .unwrap();
    }

    /// The newest picture of a stream from the computer.
    pub fn sees_stream(&self, stream: &str) -> bool {
        self.seen.lock().unwrap().watching.contains_key(stream)
    }

    pub fn sees(&self, stream: &str) -> Option<Arc<Frame>> {
        let rx = self.seen.lock().unwrap().watching.get(stream)?.clone();
        let shot = rx.borrow().clone();
        shot.map(|s| s.frame)
    }

    pub fn press(&self, seq: u32, s: PadState) {
        if let Some(p) = self.streams.lock().unwrap().get("pad") {
            p.peer.send_data(s.encode_packet(seq).to_vec());
        }
    }

    pub fn role_state(&self, role: &str) -> Value {
        let g = self.seen.lock().unwrap();
        let me = g.state["me"]["id"].as_str().unwrap_or_default();
        g.state["roles"][me][role].clone()
    }

    pub fn local(&self) -> Vec<String> {
        self.seen.lock().unwrap().local.clone()
    }
}

impl Drop for FakePhone {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn stream_of(role: &str) -> &'static str {
    match role {
        "camera" => "cam",
        "mic" => "mic",
        "gamepad" => "pad",
        "phone_screen" => "phone",
        "scan" => "desk",
        "watch" => "watch",
        "dictate" => "dictate",
        "access" => "head",
        "avatar" => "avatar",
        _ => "",
    }
}

fn signals(core: &Arc<BridgeSession>, pc: &str) -> mpsc::Sender<Message> {
    let (tx, mut rx) = mpsc::channel::<Message>(64);
    let (core, pc) = (Arc::clone(core), pc.to_owned());
    tokio::spawn(async move {
        while let Some(m) = rx.recv().await {
            let _ = core.send(&json!({"rtc": {"device_id": pc, "msg": m}}).to_string());
        }
    });
    tx
}

async fn open(
    core: &Arc<BridgeSession>,
    pc: &str,
    role: &str,
    streams: &Streams,
    stop: &Arc<AtomicBool>,
    size: &Arc<Mutex<(u32, u32)>>,
    photo: &Arc<Mutex<Option<Frame>>>,
) {
    let stream = stream_of(role);
    if stream.is_empty() {
        return;
    }
    let plan = SendPlan {
        video: matches!(
            stream,
            "cam" | "phone" | "desk" | "watch" | "head" | "avatar"
        )
        .then_some((VideoContent::Camera, 30)),
        sound: matches!(stream, "mic" | "watch" | "dictate"),
        data: stream == "pad",
        most_bits: 8_000_000,
    };
    let s = Sender::start(stream, plan, signals(core, pc), here(), Handlers::default())
        .await
        .unwrap();
    let s = Arc::new(s);
    streams
        .lock()
        .unwrap()
        .insert(stream.to_owned(), Arc::clone(&s));
    let (weak, stop, size) = (Arc::downgrade(&s), Arc::clone(stop), Arc::clone(size));
    let photo = Arc::clone(photo);
    let mut sound = SoundSender::new(Arc::clone(&s.peer), 64_000).unwrap();
    drop(s);
    let stream = stream.to_owned();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        let mut n = 0u64;
        loop {
            tick.tick().await;
            let Some(s) = weak.upgrade() else { return };
            if stop.load(Ordering::Relaxed) {
                return;
            }
            if matches!(stream.as_str(), "mic" | "watch" | "dictate") {
                // A voice-like tone that comes and goes.
                let block: Vec<f32> = (0..480u64)
                    .flat_map(|i| {
                        let t = (n * 480 + i) as f32 / 48_000.0;
                        let wave = (1..6)
                            .map(|k| {
                                (t * 160.0 * k as f32 * std::f32::consts::TAU).sin() / k as f32
                            })
                            .sum::<f32>();
                        let v = wave * 0.16 * (0.6 + 0.4 * (t * 25.0).sin());
                        [v, v]
                    })
                    .collect();
                let _ = sound.push(&block);
            }
            if matches!(
                stream.as_str(),
                "cam" | "phone" | "desk" | "watch" | "head" | "avatar"
            ) && n.is_multiple_of(3)
            {
                let (w, h) = *size.lock().unwrap();
                if let Some(v) = &s.video {
                    let real = photo.lock().unwrap().clone();
                    v.push(Arc::new(real.unwrap_or_else(|| picture(w, h, n / 3))));
                }
            }
            n += 1;
        }
    });
}

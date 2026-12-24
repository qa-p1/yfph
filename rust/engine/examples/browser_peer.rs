//! Lets a real browser talk to the engine's streams, to test against another WebRTC than our own.
//!
//! `cargo run --example browser_peer` prints its port. `POST /in/<stream>` takes an offer and gives
//! the answer, `GET /stats/<stream>` says what arrived, `POST /out` gives an offer with a moving
//! picture and a tone, and `POST /out/answer` takes the answer.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::sync::mpsc;
use yfph_core::message::Message;
use yfph_engine::media::codec::VideoContent;
use yfph_engine::media::peer::PeerOptions;
use yfph_engine::media::rtc::{Frame, Handlers, Receiver, SendPlan, Sender, SoundSender};

#[derive(Default)]
struct App {
    #[allow(clippy::type_complexity)]
    streams: Mutex<HashMap<String, (Receiver, Arc<Mutex<(u64, f32)>>)>>,
    sender: Mutex<Option<Arc<Sender>>>,
}

fn local() -> PeerOptions {
    PeerOptions {
        loopback: true,
        cable: None,
    }
}

async fn take(Path(s): Path<String>, State(app): State<Arc<App>>, sdp: String) -> String {
    let (tx, mut rx) = mpsc::channel(64);
    let heard = Arc::new(Mutex::new((0u64, 0f32)));
    let h = Arc::clone(&heard);
    let handlers = Handlers {
        sound: Some(Box::new(move |pcm| {
            let mut h = h.lock().unwrap();
            h.0 += pcm.len() as u64;
            h.1 = pcm.iter().fold(h.1, |m, v| m.max(v.abs()));
        })),
        ..Default::default()
    };
    let r = match Receiver::start(&s, &sdp, tx, local(), handlers).await {
        Ok(r) => r,
        Err(e) => return format!("error: {e}"),
    };
    let Some(Message::RtcAnswer { sdp, .. }) = rx.recv().await else {
        return "error: no answer".to_owned();
    };
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    app.streams.lock().unwrap().insert(s, (r, heard));
    sdp
}

async fn stats(Path(s): Path<String>, State(app): State<Arc<App>>) -> Json<Value> {
    let map = app.streams.lock().unwrap();
    let Some((r, heard)) = map.get(&s) else {
        return Json(json!({}));
    };
    let st = r.stats();
    let h = *heard.lock().unwrap();
    let turn = r.video().borrow().as_ref().map(|s| s.rotation);
    Json(
        json!({"w": st.width, "h": st.height, "fps": st.fps, "frames": st.frames, "lost": st.lost,
        "delay": st.delay_ms, "codec": st.codec, "samples": h.0, "peak": h.1, "turn": turn}),
    )
}

async fn give(State(app): State<Arc<App>>) -> String {
    let (tx, mut rx) = mpsc::channel(64);
    let plan = SendPlan {
        video: Some((VideoContent::Screen, 60)),
        sound: true,
        data: true,
        most_bits: 20_000_000,
    };
    let sender = match Sender::start("screen", plan, tx, local(), Handlers::default()).await {
        Ok(s) => Arc::new(s),
        Err(e) => return format!("error: {e}"),
    };
    let Some(Message::RtcOffer { sdp, .. }) = rx.recv().await else {
        return "error: no offer".to_owned();
    };
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    *app.sender.lock().unwrap() = Some(Arc::clone(&sender));
    tokio::spawn(async move {
        let Ok(mut sound) = SoundSender::new(Arc::clone(&sender.peer), 160_000) else {
            return;
        };
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        for n in 0u64..6_000 {
            tick.tick().await;
            let block: Vec<f32> = (0..480u64)
                .flat_map(|i| {
                    let t = (n * 480 + i) as f32 / 48_000.0;
                    let v = (t * 440.0 * std::f32::consts::TAU).sin() * 0.4;
                    [v, v]
                })
                .collect();
            let _ = sound.push(&block);
            if n % 2 == 0 {
                let mut f = Frame::new_blank(1920, 1080, n);
                let x = ((n * 8) % 1800) as usize;
                for row in 400..600 {
                    f.y[row * 1920 + x..row * 1920 + x + 100].fill(220);
                }
                if let Some(v) = &sender.video {
                    v.push(Arc::new(f));
                }
            }
        }
    });
    sdp
}

async fn answered(State(app): State<Arc<App>>, sdp: String) {
    if let Some(s) = app.sender.lock().unwrap().as_ref() {
        s.on_message(Message::RtcAnswer {
            s: "screen".to_owned(),
            of: None,
            sdp,
        });
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new()
        .route(
            "/",
            get(|| async { axum::response::Html("<title>t</title>") }),
        )
        .route("/in/{s}", post(take))
        .route("/stats/{s}", get(stats))
        .route("/out", post(give))
        .route("/out/answer", post(answered))
        .with_state(Arc::new(App::default()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    println!("{}", listener.local_addr()?.port());
    axum::serve(listener, app).await
}

//! One screen for a whole class: up to thirty browsers on the same network look, and cannot touch.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::Deserialize;
use tokio::sync::{oneshot, watch};

use crate::media::frame::Frame;

const PAGE: &str = include_str!("../../../../web/view/index.html");

pub const MOST_VIEWERS: usize = 30;
/// Up to this many see it move smoothly. More get fewer pictures, or the Wi-Fi is full.
const SMOOTH_VIEWERS: usize = 6;

/// How many pictures a second a class of this size gets.
pub fn pace(viewers: usize) -> u32 {
    if viewers > SMOOTH_VIEWERS {
        5
    } else {
        15
    }
}

type Picture = Option<Bytes>;

#[derive(Clone)]
struct Room {
    key: Arc<str>,
    viewers: Arc<AtomicUsize>,
    pictures: watch::Receiver<Picture>,
    frames: Arc<Frames>,
    changed: Arc<dyn Fn(usize) + Send + Sync>,
}

/// Takes frames, and makes a JPEG of the newest when somebody looks.
struct Frames {
    newest: Mutex<Option<Arc<Frame>>>,
    fresh: tokio::sync::Notify,
}

/// A class that is on. It ends when this is dropped.
pub struct Class {
    pub port: u16,
    pub key: String,
    viewers: Arc<AtomicUsize>,
    frames: Arc<Frames>,
    _stop: oneshot::Sender<()>,
    maker: tokio::task::JoinHandle<()>,
}

impl Drop for Class {
    fn drop(&mut self) {
        self.maker.abort();
    }
}

/// Red, green and blue of every point.
pub fn rgb(f: &Frame) -> Option<Vec<u8>> {
    let (w, h) = (f.width as usize, f.height as usize);
    let half = w.div_ceil(2);
    let mut rgb = vec![0u8; w * h * 3];
    for (r, row) in rgb.chunks_mut(w * 3).enumerate() {
        let y = f.y.get(r * w..(r + 1) * w)?;
        let u = f.u.get(r / 2 * half..(r / 2 + 1) * half)?;
        let v = f.v.get(r / 2 * half..(r / 2 + 1) * half)?;
        for (c, p) in row.chunks_exact_mut(3).enumerate() {
            let l = (i32::from(y[c]) - 16) * 298;
            let (u, v) = (i32::from(u[c / 2]) - 128, i32::from(v[c / 2]) - 128);
            p[0] = ((l + 409 * v + 128) >> 8).clamp(0, 255) as u8;
            p[1] = ((l - 100 * u - 208 * v + 128) >> 8).clamp(0, 255) as u8;
            p[2] = ((l + 516 * u + 128) >> 8).clamp(0, 255) as u8;
        }
    }
    Some(rgb)
}

/// The picture as a JPEG, as it goes to browsers.
pub fn jpeg(f: &Frame, quality: u8) -> Option<Vec<u8>> {
    let rgb = rgb(f)?;
    let mut out = Vec::with_capacity(rgb.len() / 18);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .encode(&rgb, f.width, f.height, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(out)
}

impl Class {
    /// `changed` hears how many look, whenever that changes.
    pub async fn open(
        changed: impl Fn(usize) + Send + Sync + 'static,
    ) -> Result<Self, std::io::Error> {
        let listener = tokio::net::TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], 0))).await?;
        let port = listener.local_addr()?.port();
        let mut raw = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut raw);
        let key = URL_SAFE_NO_PAD.encode(raw);
        let viewers = Arc::new(AtomicUsize::new(0));
        let frames = Arc::new(Frames {
            newest: Mutex::new(None),
            fresh: tokio::sync::Notify::new(),
        });
        let (tx, pictures) = watch::channel(None);
        let maker = {
            let (viewers, frames) = (Arc::clone(&viewers), Arc::clone(&frames));
            tokio::spawn(async move {
                loop {
                    frames.fresh.notified().await;
                    let from = Instant::now();
                    let looking = viewers.load(Ordering::Relaxed);
                    let newest = frames.lock().clone();
                    let (Some(f), true) = (newest, looking > 0) else {
                        continue;
                    };
                    let made = tokio::task::spawn_blocking(move || jpeg(&f, 72)).await;
                    if let Ok(Some(j)) = made {
                        tx.send_replace(Some(Bytes::from(j)));
                    }
                    let every = Duration::from_millis(1_000 / u64::from(pace(looking)));
                    if let Some(rest) = every.checked_sub(from.elapsed()) {
                        tokio::time::sleep(rest).await;
                    }
                }
            })
        };
        let room = Room {
            key: key.as_str().into(),
            viewers: Arc::clone(&viewers),
            pictures,
            frames: Arc::clone(&frames),
            changed: Arc::new(changed),
        };
        let app = Router::new()
            .route("/", get(page))
            .route("/look", get(look))
            .with_state(room);
        let (stop, stopped) = oneshot::channel::<()>();
        tokio::spawn(async move {
            tokio::select! {
                r = async { axum::serve(listener, app).await } => {
                    if let Err(e) = r {
                        log::warn!("class: {e}");
                    }
                }
                // Dropping the server also ends what it was doing.
                _ = stopped => {}
            }
        });
        Ok(Self {
            port,
            key,
            viewers,
            frames,
            _stop: stop,
            maker,
        })
    }

    pub fn viewers(&self) -> usize {
        self.viewers.load(Ordering::Relaxed)
    }

    pub fn push(&self, f: Arc<Frame>) {
        self.frames.put(f);
    }

    /// Hands over pictures without keeping the class on.
    pub fn sink(&self) -> impl Fn(Arc<Frame>) + Send + Sync + 'static {
        let to = Arc::clone(&self.frames);
        move |f| to.put(f)
    }
}

impl Frames {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Arc<Frame>>> {
        self.newest.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn put(&self, f: Arc<Frame>) {
        *self.lock() = Some(f);
        self.fresh.notify_one();
    }
}

async fn page() -> impl IntoResponse {
    // Nothing may be loaded from anywhere else.
    let only_here = "default-src 'none'; img-src blob:; connect-src 'self' ws:; \
                     style-src 'unsafe-inline'; script-src 'unsafe-inline'";
    (
        [
            (header::CONTENT_SECURITY_POLICY, only_here),
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(PAGE),
    )
}

#[derive(Deserialize)]
struct Ask {
    #[serde(default)]
    k: String,
}

/// As long for a wrong key as for a right one.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | a ^ b) == 0
}

async fn look(
    State(room): State<Room>,
    Query(ask): Query<Ask>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.on_upgrade(move |mut socket| async move {
        let refuse = |code: u16, why: &'static str| {
            Message::Close(Some(CloseFrame {
                code,
                reason: why.into(),
            }))
        };
        if !same(&ask.k, &room.key) {
            let _ = socket.send(refuse(4001, "wrong")).await;
            return;
        }
        let seat = room
            .viewers
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < MOST_VIEWERS).then_some(n + 1)
            });
        let Ok(before) = seat else {
            let _ = socket.send(refuse(4002, "full")).await;
            return;
        };
        (room.changed)(before + 1);
        // The first one to look needs a picture, also when nothing moves.
        room.frames.fresh.notify_one();
        show(&mut socket, &room).await;
        let left = room.viewers.fetch_sub(1, Ordering::Relaxed) - 1;
        (room.changed)(left);
    })
}

/// Sends the newest picture each time the browser has shown the last one, so a slow one never
/// falls behind.
async fn show(socket: &mut WebSocket, room: &Room) {
    let mut pictures = room.pictures.clone();
    pictures.mark_changed();
    let mut ready = true;
    loop {
        tokio::select! {
            got = socket.recv() => match got {
                Some(Ok(Message::Text(_))) => ready = true,
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => {}
            },
            r = pictures.changed(), if ready => {
                if r.is_err() {
                    return;
                }
                let now = pictures.borrow_and_update().clone();
                if let Some(p) = now {
                    ready = false;
                    if socket.send(Message::Binary(p)).await.is_err() {
                        return;
                    }
                }
            }
            // A browser that went away without a word is noticed by this.
            () = tokio::time::sleep(Duration::from_secs(15)) => {
                if socket.send(Message::Ping(Bytes::new())).await.is_err() {
                    return;
                }
            }
        }
    }
}

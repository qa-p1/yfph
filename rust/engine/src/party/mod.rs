//! Party: friends play in the browser of their own phone.
//!
//! A small web server on the local network, only while a party is on. The address carries a new key
//! each time. The phone that gives the party is player 1; seven more can join.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use crate::gamepad::{Pad, PadSession, PadState};
use crate::media::host::OpenPad;

const PAGE: &str = include_str!("../../../../web/party/index.html");
pub const FONT: &[u8] = include_bytes!("../../../../packages/yf_kit/fonts/BricolageGrotesque.ttf");
/// With the one who gives the party.
pub const MOST: u8 = 8;
/// Somebody who is gone this long gives the seat to the next one, when all are taken.
const GONE: Duration = Duration::from_secs(30);
/// The pens of the board, in the order of the players.
const INKS: [&str; 8] = [
    "cobalt", "sun", "pine", "brick", "plum", "apricot", "ink", "mist",
];

/// What somebody has in the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Gamepad,
    Wheel,
    Two,
    Buzzer,
    Draw,
}

impl Mode {
    /// A game sees it as a controller.
    fn plays(self) -> bool {
        matches!(self, Mode::Gamepad | Mode::Wheel | Mode::Two)
    }
}

/// What the one who gives the party wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Wish {
    pub mode: Mode,
    /// Friends may choose something else for themselves.
    pub pick: bool,
    /// The first press of the buzzer locks it for the others.
    pub lock: bool,
    /// The game has started. Before that, nothing that is pressed counts.
    pub started: bool,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            mode: Mode::Gamepad,
            pick: true,
            lock: true,
            started: false,
        }
    }
}

/// What a party does to the computer around it.
pub enum Event {
    /// Something that the page of the host shows.
    Changed,
    /// A change of the whiteboard.
    Board(Value),
    /// The computer cannot make controllers.
    NoPad(String),
}

type Tell = Arc<dyn Fn(Event) + Send + Sync>;

struct Seat {
    n: u8,
    token: String,
    /// What this friend chose. It holds until the host gives everybody something else.
    own: Option<Mode>,
    out: Option<mpsc::UnboundedSender<Message>>,
    /// Counts the sockets of this seat, so that an old one does not end a new one.
    visit: u64,
    left: Instant,
    pad: Option<std::sync::mpsc::Sender<PadState>>,
}

struct Room {
    wish: Wish,
    seats: Vec<Seat>,
    removed: VecDeque<String>,
    winner: Option<u8>,
    visits: u64,
}

struct Table {
    key: String,
    room: Mutex<Room>,
    open: OpenPad,
    tell: Tell,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
enum Said {
    Pad(PadState),
    Pick { mode: Mode },
    Buzz,
    Line { id: u32, w: f64, p: Vec<f64> },
    More { id: u32, p: Vec<f64> },
}

fn text(v: &Value) -> Message {
    Message::Text(v.to_string().into())
}

fn goodbye(code: u16) -> Message {
    Message::Close(Some(CloseFrame {
        code,
        reason: "".into(),
    }))
}

impl Seat {
    fn say(&self, v: &Value) {
        if let Some(o) = &self.out {
            let _ = o.send(text(v));
        }
    }

    fn mode(&self, w: &Wish) -> Mode {
        self.own.filter(|_| w.pick).unwrap_or(w.mode)
    }

    /// Tells the browser who it is and what it holds.
    fn greet(&self, w: &Wish, winner: Option<u8>) {
        self.say(&json!({
            "t": "you", "n": self.n, "mode": self.mode(w), "pick": w.pick, "started": w.started,
            "winner": winner,
        }));
    }
}

/// Points come from strangers: only numbers on the board, and not more than a finger can make.
fn points(p: &[f64]) -> Vec<f64> {
    p.chunks_exact(2)
        .take(200)
        .filter(|c| c[0].is_finite() && c[1].is_finite())
        .flat_map(|c| [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0 / BOARD), 0.5])
        .collect()
}

/// Width by height of the drawing.
const BOARD: f64 = 1.5;

impl Table {
    fn lock(&self) -> MutexGuard<'_, Room> {
        self.room.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Gives a seat: the same one to somebody who was here before.
    fn sit(&self, token: &str) -> Result<(u8, u64, mpsc::UnboundedReceiver<Message>), u16> {
        let mut g = self.lock();
        if g.removed.iter().any(|t| t == token) {
            return Err(4003);
        }
        g.visits += 1;
        let visit = g.visits;
        let (tx, rx) = mpsc::unbounded_channel();
        let (wish, winner) = (g.wish, g.winner);
        let at = match g.seats.iter().position(|s| s.token == token) {
            Some(i) => i,
            None => {
                let free = (2..=MOST).find(|n| g.seats.iter().all(|s| s.n != *n));
                let n = match free {
                    Some(n) => n,
                    None => {
                        let gone = g
                            .seats
                            .iter()
                            .enumerate()
                            .filter(|(_, s)| s.out.is_none() && s.left.elapsed() > GONE)
                            .min_by_key(|(_, s)| s.left)
                            .map(|(i, _)| i)
                            .ok_or(4002u16)?;
                        g.seats.remove(gone).n
                    }
                };
                g.seats.push(Seat {
                    n,
                    token: token.to_owned(),
                    own: None,
                    out: None,
                    visit: 0,
                    left: Instant::now(),
                    pad: None,
                });
                g.seats.len() - 1
            }
        };
        let s = &mut g.seats[at];
        if let Some(old) = s.out.replace(tx) {
            let _ = old.send(goodbye(4004));
        }
        s.visit = visit;
        s.greet(&wish, winner);
        let n = s.n;
        drop(g);
        (self.tell)(Event::Changed);
        Ok((n, visit, rx))
    }

    fn leave(&self, visit: u64) {
        let mut g = self.lock();
        let Some(s) = g.seats.iter_mut().find(|s| s.visit == visit) else {
            return;
        };
        (s.out, s.pad, s.left) = (None, None, Instant::now());
        drop(g);
        (self.tell)(Event::Changed);
    }

    fn hear(self: &Arc<Self>, n: u8, said: Said) {
        let mut g = self.lock();
        let wish = g.wish;
        let winner = g.winner;
        let Some(s) = g.seats.iter_mut().find(|s| s.n == n) else {
            return;
        };
        let mode = s.mode(&wish);
        match said {
            Said::Pick { mode } if wish.pick => {
                s.own = Some(mode);
                s.pad = None;
                s.greet(&wish, winner);
                drop(g);
                (self.tell)(Event::Changed);
            }
            _ if !wish.started => {}
            Said::Pad(p) if mode.plays() => {
                if s.pad.is_none() {
                    s.pad = Some(self.controller(s.out.clone()));
                }
                if let Some(to) = &s.pad {
                    let _ = to.send(p);
                }
            }
            Said::Buzz if mode == Mode::Buzzer => {
                if wish.lock && winner.is_some() {
                    return;
                }
                g.winner = Some(n);
                for s in &g.seats {
                    s.say(&json!({ "t": "buzz", "n": n, "lock": wish.lock }));
                }
                drop(g);
                (self.tell)(Event::Changed);
            }
            Said::Line { id, w, p } if mode == Mode::Draw => {
                drop(g);
                let pts = points(&p);
                let w = if w.is_finite() {
                    w.clamp(0.002, 0.03)
                } else {
                    0.008
                };
                let ink = INKS[usize::from(n - 1) % INKS.len()];
                (self.tell)(Event::Board(json!({
                    "do": "stroke", "s": { "id": line(n, id), "ink": ink, "w": w, "pts": pts },
                })));
            }
            Said::More { id, p } if mode == Mode::Draw => {
                drop(g);
                (self.tell)(Event::Board(json!({
                    "do": "more", "id": line(n, id), "pts": points(&p),
                })));
            }
            _ => {}
        }
    }

    /// One controller of the computer for one player. It is gone when the sender is.
    fn controller(
        self: &Arc<Self>,
        out: Option<mpsc::UnboundedSender<Message>>,
    ) -> std::sync::mpsc::Sender<PadState> {
        let (tx, rx) = std::sync::mpsc::channel::<PadState>();
        let (open, tell) = (Arc::clone(&self.open), Arc::clone(&self.tell));
        std::thread::spawn(move || {
            let pad = match open() {
                Ok(p) => p,
                Err(f) => {
                    tell(Event::NoPad(f.message));
                    // It is not tried again with every press.
                    while rx.recv().is_ok() {}
                    return;
                }
            };
            let mut rumble = pad.rumble();
            let mut pad = PadSession::new(pad);
            let mut seq = 0u32;
            loop {
                match rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(p) => {
                        seq = seq.wrapping_add(1);
                        pad.feed(seq, p, Instant::now());
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        pad.tick(Instant::now());
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if rumble.has_changed().unwrap_or(false) {
                    let (small, large) = *rumble.borrow_and_update();
                    if let Some(o) = &out {
                        let _ = o.send(text(&json!({ "t": "rumble", "v": small.max(large) })));
                    }
                }
            }
            pad.release_all();
        });
        tx
    }
}

/// Lines of different players must not have the same number.
fn line(n: u8, id: u32) -> u64 {
    u64::from(n) * 10_000_000 + u64::from(id % 10_000_000)
}

/// A party that is on. It ends when this is dropped.
pub struct Party {
    pub port: u16,
    table: Arc<Table>,
    _stop: oneshot::Sender<()>,
}

/// One who plays, for the page of the host.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Player {
    pub n: u8,
    pub mode: Mode,
    pub here: bool,
}

impl Party {
    pub async fn open(
        wish: Wish,
        open: OpenPad,
        tell: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Self, std::io::Error> {
        let at = SocketAddr::from(([0, 0, 0, 0], 0));
        let listener = tokio::net::TcpListener::bind(at).await?;
        let port = listener.local_addr()?.port();
        let mut raw = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut raw);
        let table = Arc::new(Table {
            key: URL_SAFE_NO_PAD.encode(raw),
            room: Mutex::new(Room {
                wish,
                seats: Vec::new(),
                removed: VecDeque::new(),
                winner: None,
                visits: 0,
            }),
            open,
            tell: Arc::new(tell),
        });
        let app = Router::new()
            .route("/", get(page))
            .route("/font", get(font))
            .route("/play", get(play))
            .with_state(Arc::clone(&table));
        let (stop, stopped) = oneshot::channel::<()>();
        tokio::spawn(async move {
            tokio::select! {
                r = async { axum::serve(listener, app).await } => {
                    if let Err(e) = r {
                        log::warn!("party: {e}");
                    }
                }
                _ = stopped => {}
            }
        });
        Ok(Self {
            port,
            table,
            _stop: stop,
        })
    }

    pub fn key(&self) -> &str {
        &self.table.key
    }

    pub fn set(&self, wish: Wish) {
        let mut g = self.table.lock();
        let old = std::mem::replace(&mut g.wish, wish);
        if old == wish {
            return;
        }
        if old.lock != wish.lock || old.mode != wish.mode || old.started != wish.started {
            g.winner = None;
        }
        for s in &mut g.seats {
            // The host gives everybody something new.
            if old.mode != wish.mode {
                s.own = None;
            }
            if !wish.started || !s.mode(&wish).plays() || old.mode != wish.mode {
                s.pad = None;
            }
            s.greet(&wish, None);
        }
        let draws = |w: &Wish| w.started && w.mode == Mode::Draw;
        let fresh = draws(&wish) && !draws(&old);
        drop(g);
        if fresh {
            self.clean();
        }
        (self.table.tell)(Event::Changed);
    }

    fn clean(&self) {
        (self.table.tell)(Event::Board(json!({ "do": "open", "ratio": BOARD })));
    }

    /// The next round: the buzzer is free, and the drawing is empty.
    pub fn again(&self) {
        let mut g = self.table.lock();
        g.winner = None;
        for s in &g.seats {
            s.say(&json!({ "t": "again" }));
        }
        let draws = g.wish.started && g.wish.mode == Mode::Draw;
        drop(g);
        if draws {
            self.clean();
        }
        (self.table.tell)(Event::Changed);
    }

    pub fn remove(&self, n: u8) {
        let mut g = self.table.lock();
        let Some(i) = g.seats.iter().position(|s| s.n == n) else {
            return;
        };
        let s = g.seats.remove(i);
        if let Some(o) = &s.out {
            let _ = o.send(goodbye(4003));
        }
        g.removed.push_back(s.token);
        if g.removed.len() > 64 {
            g.removed.pop_front();
        }
        drop(g);
        (self.table.tell)(Event::Changed);
    }

    pub fn players(&self) -> Vec<Player> {
        let g = self.table.lock();
        let mut all: Vec<Player> = g
            .seats
            .iter()
            .map(|s| Player {
                n: s.n,
                mode: s.mode(&g.wish),
                here: s.out.is_some(),
            })
            .collect();
        all.sort_by_key(|p| p.n);
        all
    }

    pub fn winner(&self) -> Option<u8> {
        self.table.lock().winner
    }
}

impl Drop for Party {
    fn drop(&mut self) {
        let mut g = self.table.lock();
        for s in &mut g.seats {
            s.pad = None;
            if let Some(o) = s.out.take() {
                let _ = o.send(goodbye(4005));
            }
        }
    }
}

async fn page() -> impl IntoResponse {
    let only_here = "default-src 'none'; connect-src 'self' ws:; font-src 'self'; \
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

pub async fn font() -> impl IntoResponse {
    let long = "public, max-age=86400";
    (
        [
            (header::CONTENT_TYPE, "font/ttf"),
            (header::CACHE_CONTROL, long),
        ],
        FONT,
    )
}

#[derive(Deserialize)]
struct Ask {
    #[serde(default)]
    k: String,
    /// Made by the browser, to get the same seat after it was loaded again.
    #[serde(default)]
    me: String,
}

async fn play(
    State(table): State<Arc<Table>>,
    Query(ask): Query<Ask>,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    ws.max_message_size(16 * 1024)
        .on_upgrade(move |mut socket| async move {
            if !crate::wall::class::same(&ask.k, &table.key) {
                let _ = socket.send(goodbye(4001)).await;
                return;
            }
            if !(8..=64).contains(&ask.me.len()) {
                let _ = socket.send(goodbye(4001)).await;
                return;
            }
            match table.sit(&ask.me) {
                Ok((n, visit, out)) => {
                    talk(&mut socket, &table, n, out).await;
                    table.leave(visit);
                }
                Err(code) => {
                    let _ = socket.send(goodbye(code)).await;
                }
            }
        })
}

async fn talk(
    socket: &mut WebSocket,
    table: &Arc<Table>,
    n: u8,
    mut out: mpsc::UnboundedReceiver<Message>,
) {
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            got = socket.recv() => match got {
                Some(Ok(Message::Text(t))) => {
                    heard = Instant::now();
                    if let Ok(said) = serde_json::from_str::<Said>(&t) {
                        table.hear(n, said);
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                Some(Ok(_)) => heard = Instant::now(),
            },
            m = out.recv() => {
                let Some(m) = m else { return };
                let last = matches!(m, Message::Close(_));
                if socket.send(m).await.is_err() || last {
                    return;
                }
            }
            // A browser that went away without a word is noticed by this.
            () = tokio::time::sleep(Duration::from_secs(5)) => {
                if heard.elapsed() > Duration::from_secs(14)
                    || socket.send(Message::Ping(axum::body::Bytes::new())).await.is_err()
                {
                    return;
                }
            }
        }
    }
}

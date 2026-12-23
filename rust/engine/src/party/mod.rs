//! Party mode local HTTP + WebSocket controller server (G4).
//!
//! Runs only while Party mode is active, issues a fresh 16-byte key each session,
//! supports up to 8 players, preserves player numbers across reloads, resolves
//! buzzers by arrival order on the computer, and closes the listening port on stop.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::{broadcast, oneshot};

/// Embedded single-file Party controller web page (zero external dependencies).
pub const PARTY_HTML: &str = include_str!("../../../../web/party/index.html");

/// Maximum concurrent Party players.
pub const MAX_PLAYERS: usize = 8;

/// Controller layout sent to browser players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartyMode {
    Gamepad,
    TwoButtons,
    Buzzer,
    Draw,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyPlayer {
    pub number: u8,
    pub token: String,
    pub mode: PartyMode,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PartyServerMsg {
    Welcome { player: u8, mode: PartyMode },
    Mode { mode: PartyMode },
    BuzzResult { winner: u8 },
    BuzzReset,
    Kicked,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum PartyClientMsg {
    Btn { btn: String, down: bool },
    Buzz,
    Draw { x: f32, y: f32 },
}

#[derive(Debug, Clone)]
pub struct BuzzRecord {
    pub player: u8,
    pub arrived_at: Instant,
}

struct PartyInner {
    key: String,
    mode: PartyMode,
    players: Vec<PartyPlayer>,
    token_to_number: HashMap<String, u8>,
    kicked_tokens: Vec<String>,
    buzzer_locked: bool,
    buzzer_winner: Option<BuzzRecord>,
    last_inputs: Vec<(u8, String, bool)>,
    tx: broadcast::Sender<PartyServerMsg>,
}

/// Shared state for an active Party session.
#[derive(Clone)]
pub struct PartyState {
    inner: Arc<Mutex<PartyInner>>,
}

impl PartyState {
    pub fn new(mode: PartyMode) -> Self {
        let mut raw = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut raw);
        let key = URL_SAFE_NO_PAD.encode(raw);
        let (tx, _rx) = broadcast::channel(64);
        Self {
            inner: Arc::new(Mutex::new(PartyInner {
                key,
                mode,
                players: Vec::new(),
                token_to_number: HashMap::new(),
                kicked_tokens: Vec::new(),
                buzzer_locked: false,
                buzzer_winner: None,
                last_inputs: Vec::new(),
                tx,
            })),
        }
    }

    pub fn key(&self) -> String {
        self.inner.lock().map(|g| g.key.clone()).unwrap_or_default()
    }

    pub fn verify_key(&self, candidate: &str) -> bool {
        let expected = self.key();
        if expected.len() != candidate.len() {
            return false;
        }
        // Constant-time byte comparison.
        let mut diff = 0u8;
        for (a, b) in expected.bytes().zip(candidate.bytes()) {
            diff |= a ^ b;
        }
        diff == 0
    }

    /// Joins or reconnects a player using `token`. Reloading with the same token keeps the same number.
    pub fn join_or_reconnect(&self, token: &str) -> Option<(u8, PartyMode)> {
        let mut g = self.inner.lock().ok()?;
        if g.kicked_tokens.iter().any(|k| k == token) {
            return None;
        }
        if let Some(&num) = g.token_to_number.get(token) {
            if let Some(p) = g.players.iter_mut().find(|p| p.number == num) {
                p.connected = true;
                return Some((num, p.mode));
            }
        }
        if g.players.len() >= MAX_PLAYERS {
            return None;
        }
        let next_num =
            (1..=(MAX_PLAYERS as u8)).find(|n| !g.players.iter().any(|p| p.number == *n))?;
        let mode = g.mode;
        g.players.push(PartyPlayer {
            number: next_num,
            token: token.to_string(),
            mode,
            connected: true,
        });
        g.token_to_number.insert(token.to_string(), next_num);
        Some((next_num, mode))
    }

    pub fn disconnect(&self, token: &str) {
        if let Ok(mut g) = self.inner.lock() {
            if let Some(p) = g.players.iter_mut().find(|p| p.token == token) {
                p.connected = false;
            }
        }
    }

    pub fn remove_player(&self, number: u8) -> bool {
        let Ok(mut g) = self.inner.lock() else {
            return false;
        };
        if let Some(idx) = g.players.iter().position(|p| p.number == number) {
            let removed = g.players.remove(idx);
            g.token_to_number.remove(&removed.token);
            g.kicked_tokens.push(removed.token);
            let _ = g.tx.send(PartyServerMsg::Kicked);
            return true;
        }
        false
    }

    pub fn set_mode(&self, mode: PartyMode) {
        if let Ok(mut g) = self.inner.lock() {
            g.mode = mode;
            for p in &mut g.players {
                p.mode = mode;
            }
            let _ = g.tx.send(PartyServerMsg::Mode { mode });
        }
    }

    /// Registers a buzz at `now`. First arrival locks the buzzer and returns `Some(winner)`.
    pub fn buzz(&self, player: u8, now: Instant) -> Option<u8> {
        let mut g = self.inner.lock().ok()?;
        if g.buzzer_locked {
            return None;
        }
        g.buzzer_locked = true;
        g.buzzer_winner = Some(BuzzRecord {
            player,
            arrived_at: now,
        });
        let _ = g.tx.send(PartyServerMsg::BuzzResult { winner: player });
        Some(player)
    }

    pub fn reset_buzzer(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.buzzer_locked = false;
            g.buzzer_winner = None;
            let _ = g.tx.send(PartyServerMsg::BuzzReset);
        }
    }

    pub fn buzzer_winner(&self) -> Option<u8> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.buzzer_winner.as_ref().map(|r| r.player))
    }

    pub fn players(&self) -> Vec<PartyPlayer> {
        self.inner
            .lock()
            .map(|g| g.players.clone())
            .unwrap_or_default()
    }

    fn record_button(&self, player: u8, btn: String, down: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.last_inputs.push((player, btn, down));
        }
    }

    fn subscribe(&self) -> broadcast::Receiver<PartyServerMsg> {
        match self.inner.lock() {
            Ok(g) => g.tx.subscribe(),
            Err(_) => {
                let (_tx, rx) = broadcast::channel(1);
                rx
            }
        }
    }
}

#[derive(Deserialize)]
struct PlayQuery {
    k: Option<String>,
    t: Option<String>,
}

async fn index_handler() -> Html<&'static str> {
    Html(PARTY_HTML)
}

async fn play_handler(
    State(state): State<PartyState>,
    Query(q): Query<PlayQuery>,
    ws: Result<WebSocketUpgrade, axum::extract::ws::rejection::WebSocketUpgradeRejection>,
) -> impl IntoResponse {
    let key = q.k.unwrap_or_default();
    if !state.verify_key(&key) {
        return (StatusCode::FORBIDDEN, "Missing or invalid party key").into_response();
    }
    let Ok(ws) = ws else {
        return (StatusCode::BAD_REQUEST, "WebSocket upgrade required").into_response();
    };
    let token = q.t.filter(|t| !t.is_empty()).unwrap_or_else(|| {
        let mut r = [0u8; 8];
        rand::thread_rng().fill_bytes(&mut r);
        URL_SAFE_NO_PAD.encode(r)
    });
    let Some((player_num, mode)) = state.join_or_reconnect(&token) else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            "Party is full (8 players max)",
        )
            .into_response();
    };
    ws.on_upgrade(move |socket| handle_socket(socket, state, token, player_num, mode))
        .into_response()
}

async fn handle_socket(
    mut socket: WebSocket,
    state: PartyState,
    token: String,
    player_num: u8,
    mode: PartyMode,
) {
    let welcome = PartyServerMsg::Welcome {
        player: player_num,
        mode,
    };
    if let Ok(json) = serde_json::to_string(&welcome) {
        if socket.send(Message::Text(json.into())).await.is_err() {
            state.disconnect(&token);
            return;
        }
    }
    let mut rx = state.subscribe();
    loop {
        tokio::select! {
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        if let Ok(msg) = serde_json::from_str::<PartyClientMsg>(&text) {
                            match msg {
                                PartyClientMsg::Btn { btn, down } => {
                                    state.record_button(player_num, btn, down);
                                }
                                PartyClientMsg::Buzz => {
                                    let _ = state.buzz(player_num, Instant::now());
                                }
                                PartyClientMsg::Draw { x, y } => {
                                    state.record_button(
                                        player_num,
                                        format!("draw:{x:.3},{y:.3}"),
                                        true,
                                    );
                                }
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
            broadcast_msg = rx.recv() => {
                if let Ok(msg) = broadcast_msg {
                    if let Ok(json) = serde_json::to_string(&msg) {
                        if socket.send(Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    }
    state.disconnect(&token);
}

/// Running Party mode HTTP+WebSocket server handle. Calling `stop()` closes the port cleanly.
pub struct PartyServer {
    addr: SocketAddr,
    state: PartyState,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: Option<tokio::task::JoinHandle<()>>,
}

impl PartyServer {
    pub async fn start(bind: SocketAddr, mode: PartyMode) -> Result<Self, std::io::Error> {
        let listener = TcpListener::bind(bind).await?;
        let addr = listener.local_addr()?;
        let state = PartyState::new(mode);
        let app = Router::new()
            .route("/", get(index_handler))
            .route("/play", get(play_handler))
            .with_state(state.clone());

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let join = tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        Ok(Self {
            addr,
            state,
            shutdown_tx: Some(shutdown_tx),
            join: Some(join),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn state(&self) -> &PartyState {
        &self.state
    }

    /// Builds the QR join URL containing the session's 16-byte key.
    pub fn qr_url(&self, host_ip: &str) -> String {
        format!(
            "http://{}:{}/?k={}",
            host_ip,
            self.addr.port(),
            self.state.key()
        )
    }

    /// Stops the Party server and closes the TCP listener completely.
    pub async fn stop(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(j) = self.join.take() {
            let _ = j.await;
        }
    }
}

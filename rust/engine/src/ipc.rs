use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use rand::rngs::OsRng;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinHandle;
use yfph_core::error::CoreError;
use yfph_core::message::{Command, Message};
use yfph_core::model::{AppFailure, DeviceId, FailureCode, RoleId};

use crate::session::{PreviewFrame, Session};

/// Name of the loopback discovery file written in the app data folder.
pub const ENGINE_JSON_FILE: &str = "engine.json";

/// IPC frame kind byte for UTF-8 JSON payloads.
pub const IPC_KIND_JSON: u8 = 0;

/// IPC frame kind byte for binary RGBA preview frames.
pub const IPC_KIND_PREVIEW: u8 = 1;

/// Maximum IPC frame body size (16 MiB).
pub const MAX_IPC_FRAME: usize = 16 * 1024 * 1024;

/// Maximum time a new loopback client has to send its auth token frame.
pub const AUTH_TIMEOUT: Duration = Duration::from_secs(3);

/// Default orphan shutdown delay after the last client disconnects without `Quit`.
pub const DEFAULT_ORPHAN_TIMEOUT: Duration = Duration::from_secs(5);

/// Contents of `<dir>/engine.json` used by Flutter clients to authenticate to the engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    pub port: u16,
    pub token: String,
    pub pid: u32,
}

#[derive(Deserialize)]
struct AuthFrame {
    token: String,
    /// Only a visit, as of the command line. It does not keep the engine running.
    #[serde(default)]
    visit: bool,
}

#[derive(Deserialize)]
struct WatchFrame {
    #[serde(default)]
    preview: Option<Vec<DeviceId>>,
    #[serde(default)]
    levels: Option<Vec<RoleId>>,
}

#[derive(Deserialize)]
struct RtcForwardFrame {
    device_id: DeviceId,
    msg: Message,
}

/// Writes one IPC frame: `[body_len: u32 BE][kind: u8][body bytes]`.
pub async fn write_ipc_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    kind: u8,
    body: &[u8],
) -> Result<(), CoreError> {
    if body.len() > MAX_IPC_FRAME {
        return Err(CoreError::Protocol("ipc frame exceeds 16 MiB".into()));
    }
    let len = u32::try_from(body.len())
        .map_err(|_| CoreError::Protocol("ipc frame length overflow".into()))?;
    let mut header = [0u8; 5];
    header[..4].copy_from_slice(&len.to_be_bytes());
    header[4] = kind;
    writer.write_all(&header).await?;
    writer.write_all(body).await?;
    writer.flush().await?;
    Ok(())
}

/// Reads one IPC frame: `[body_len: u32 BE][kind: u8][body bytes]`.
pub async fn read_ipc_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<(u8, Vec<u8>), CoreError> {
    let mut header = [0u8; 5];
    reader.read_exact(&mut header).await?;
    let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let kind = header[4];
    if len > MAX_IPC_FRAME {
        return Err(CoreError::Protocol(format!(
            "ipc frame length {len} exceeds {MAX_IPC_FRAME}"
        )));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    Ok((kind, body))
}

/// Encodes a [`PreviewFrame`] into the Kind 1 binary body:
/// `[dev_id_len: u8][dev_id utf8][width: u16 BE][height: u16 BE][rgba bytes]`.
pub fn encode_preview_frame(frame: &PreviewFrame) -> Result<Vec<u8>, CoreError> {
    let id_bytes = frame.device_id.as_bytes();
    let id_len = u8::try_from(id_bytes.len())
        .map_err(|_| CoreError::Protocol("preview device_id longer than 255 bytes".into()))?;
    let mut out = Vec::with_capacity(1 + id_bytes.len() + 4 + frame.rgba.len());
    out.push(id_len);
    out.extend_from_slice(id_bytes);
    out.extend_from_slice(&frame.width.to_be_bytes());
    out.extend_from_slice(&frame.height.to_be_bytes());
    out.extend_from_slice(&frame.rgba);
    Ok(out)
}

/// Loopback TCP IPC server bridging the Flutter desktop app and [`Session`].
pub struct IpcServer {
    dir: PathBuf,
    info: EngineInfo,
    stop_tx: watch::Sender<bool>,
    accept_handle: Option<JoinHandle<()>>,
    orphan_timer: Arc<Mutex<Option<JoinHandle<()>>>>,
}

struct IpcShared {
    session: Arc<Session>,
    token: String,
    active_clients: AtomicUsize,
    had_client: AtomicBool,
    orphan_timeout: Option<Duration>,
    orphan_timer: Arc<Mutex<Option<JoinHandle<()>>>>,
    stop_tx: watch::Sender<bool>,
}

impl IpcServer {
    /// Starts listening on `127.0.0.1:0`, writes `<dir>/engine.json` (mode `0600` on Unix),
    /// and begins accepting authenticated clients.
    pub async fn start(
        dir: PathBuf,
        session: Arc<Session>,
        orphan_timeout: Option<Duration>,
    ) -> Result<Self, CoreError> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let port = listener.local_addr()?.port();

        let mut token_bytes = [0u8; 32];
        OsRng.fill_bytes(&mut token_bytes);
        let token = URL_SAFE_NO_PAD.encode(token_bytes);

        let info = EngineInfo {
            port,
            token: token.clone(),
            pid: std::process::id(),
        };
        write_engine_json(&dir, &info)?;

        let (stop_tx, mut stop_rx) = watch::channel(false);
        let orphan_timer = Arc::new(Mutex::new(None));

        let shared = Arc::new(IpcShared {
            session: Arc::clone(&session),
            token,
            active_clients: AtomicUsize::new(0),
            had_client: AtomicBool::new(false),
            orphan_timeout,
            orphan_timer: Arc::clone(&orphan_timer),
            stop_tx: stop_tx.clone(),
        });

        // Propagate Session Quit to IPC stop channel.
        let mut quit_rx = session.subscribe_quit();
        let stop_tx_quit = stop_tx.clone();
        tokio::spawn(async move {
            loop {
                if *quit_rx.borrow() {
                    let _ = stop_tx_quit.send(true);
                    break;
                }
                if quit_rx.changed().await.is_err() {
                    break;
                }
            }
        });

        let accept_shared = Arc::clone(&shared);
        let accept_handle = tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    changed = stop_rx.changed() => {
                        if changed.is_err() || *stop_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, _)) => {
                                let conn_shared = Arc::clone(&accept_shared);
                                tokio::spawn(async move {
                                    if let Err(err) = handle_client(conn_shared, stream).await {
                                        log::debug!("ipc client closed: {err}");
                                    }
                                });
                            }
                            Err(err) => {
                                log::warn!("ipc accept error: {err}");
                            }
                        }
                    }
                }
            }
        });

        Ok(Self {
            dir,
            info,
            stop_tx,
            accept_handle: Some(accept_handle),
            orphan_timer,
        })
    }

    /// Returns the `engine.json` metadata (`port`, `token`, `pid`).
    pub fn info(&self) -> &EngineInfo {
        &self.info
    }

    /// Waits until the IPC server stops (via `Quit`, orphan timeout, or [`Self::stop`]).
    pub async fn wait_stopped(&self) {
        let mut rx = self.stop_tx.subscribe();
        while !*rx.borrow() {
            if rx.changed().await.is_err() {
                break;
            }
        }
    }

    /// Stops accepting connections and removes `engine.json`.
    pub fn stop(&mut self) {
        let _ = self.stop_tx.send(true);
        if let Some(handle) = self.accept_handle.take() {
            handle.abort();
        }
        cancel_orphan_timer(&self.orphan_timer);
        remove_engine_json(&self.dir);
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn handle_client(shared: Arc<IpcShared>, mut stream: TcpStream) -> Result<(), CoreError> {
    stream.set_nodelay(true)?;

    // First frame MUST authenticate with the exact token within AUTH_TIMEOUT.
    let auth_res = tokio::time::timeout(AUTH_TIMEOUT, read_ipc_frame(&mut stream)).await;
    let Ok(Ok((kind, body))) = auth_res else {
        return Err(CoreError::Refused);
    };
    if kind != IPC_KIND_JSON {
        return Err(CoreError::Refused);
    }
    let Ok(auth) = serde_json::from_slice::<AuthFrame>(&body) else {
        return Err(CoreError::Refused);
    };
    if !constant_time_eq(auth.token.as_bytes(), shared.token.as_bytes()) {
        return Err(CoreError::Refused);
    }

    if auth.visit {
        return run_authenticated_client(shared, stream).await;
    }

    // Authenticated: track active client count & cancel any pending orphan timer.
    shared.had_client.store(true, Ordering::Relaxed);
    shared.active_clients.fetch_add(1, Ordering::AcqRel);
    cancel_orphan_timer(&shared.orphan_timer);

    let result = run_authenticated_client(Arc::clone(&shared), stream).await;

    let remaining = shared.active_clients.fetch_sub(1, Ordering::AcqRel) - 1;
    if remaining == 0 && !*shared.stop_tx.borrow() {
        if let Some(delay) = shared.orphan_timeout {
            schedule_orphan_shutdown(Arc::clone(&shared), delay);
        }
    }

    result
}

async fn run_authenticated_client(
    shared: Arc<IpcShared>,
    stream: TcpStream,
) -> Result<(), CoreError> {
    let (mut read_half, mut write_half) = stream.into_split();
    let (out_tx, mut out_rx) = mpsc::channel::<(u8, Vec<u8>)>(256);

    // Send initial CoreState immediately upon successful auth.
    let initial_state = shared.session.state();
    let initial_json = serde_json::to_vec(&json!({ "state": initial_state }))?;
    let _ = out_tx.send((IPC_KIND_JSON, initial_json)).await;

    let watched_previews = Arc::new(Mutex::new(HashSet::<DeviceId>::new()));
    let watched_levels = Arc::new(Mutex::new(HashSet::<RoleId>::new()));

    let mut state_rx = shared.session.subscribe_state();
    let mut event_rx = shared.session.subscribe_events();
    let mut levels_rx = shared.session.subscribe_levels();
    let mut preview_rx = shared.session.subscribe_preview();
    let mut stop_rx = shared.stop_tx.subscribe();

    // Writer task serializes frames sequentially to the socket.
    let writer_task = tokio::spawn(async move {
        while let Some((kind, body)) = out_rx.recv().await {
            if write_ipc_frame(&mut write_half, kind, &body).await.is_err() {
                break;
            }
        }
        let _ = write_half.shutdown().await;
    });

    // Push forwarder task subscribes to state/events/levels/previews.
    let push_tx = out_tx.clone();
    let wp_push = Arc::clone(&watched_previews);
    let wl_push = Arc::clone(&watched_levels);
    let mut stop_rx_push = shared.stop_tx.subscribe();
    let push_task = tokio::spawn(async move {
        // Mark initial value as already seen so we only emit subsequent changes.
        let _ = state_rx.borrow_and_update();

        loop {
            tokio::select! {
                biased;
                changed = stop_rx_push.changed() => {
                    if changed.is_err() || *stop_rx_push.borrow() {
                        break;
                    }
                }
                res = state_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                    let state = state_rx.borrow_and_update().clone();
                    if let Ok(bytes) = serde_json::to_vec(&json!({ "state": state })) {
                        if push_tx.send((IPC_KIND_JSON, bytes)).await.is_err() {
                            break;
                        }
                    }
                }
                res = event_rx.recv() => {
                    match res {
                        Ok(ev) => {
                            if let Ok(bytes) = serde_json::to_vec(&json!({ "event": ev })) {
                                if push_tx.send((IPC_KIND_JSON, bytes)).await.is_err() {
                                    break;
                                }
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
                res = levels_rx.recv() => {
                    match res {
                        Ok(lvl) => {
                            let watching = wl_push
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .contains(&lvl.role);
                            if watching {
                                if let Ok(bytes) = serde_json::to_vec(&json!({ "levels": lvl })) {
                                    if push_tx.try_send((IPC_KIND_JSON, bytes)).is_err() {
                                        // Drop stale meter samples if client falls behind.
                                    }
                                }
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
                res = preview_rx.recv() => {
                    match res {
                        Ok(frame) => {
                            let watching = wp_push
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .contains(&frame.device_id);
                            if watching {
                                if let Ok(body) = encode_preview_frame(&frame) {
                                    let _ = push_tx.try_send((IPC_KIND_PREVIEW, body));
                                }
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    // Reader loop processes commands, input events, RTC signals, and watch updates.
    loop {
        let frame = tokio::select! {
            biased;
            changed = stop_rx.changed() => {
                if changed.is_err() || *stop_rx.borrow() {
                    break;
                }
                continue;
            }
            res = read_ipc_frame(&mut read_half) => {
                match res {
                    Ok(f) => f,
                    Err(_) => break,
                }
            }
        };

        let (kind, body) = frame;
        if kind != IPC_KIND_JSON {
            continue;
        }
        let Ok(val) = serde_json::from_slice::<Value>(&body) else {
            continue;
        };

        if let Some(input_val) = val.get("input") {
            if let Ok(msg) = serde_json::from_value::<Message>(input_val.clone()) {
                shared.session.send_input(msg);
            }
            continue;
        }

        if let Some(rtc_val) = val.get("rtc") {
            if let Ok(rtc) = serde_json::from_value::<RtcForwardFrame>(rtc_val.clone()) {
                shared.session.send_rtc(&rtc.device_id, rtc.msg);
            }
            continue;
        }

        if let Some(watch_val) = val.get("watch") {
            if let Ok(watch) = serde_json::from_value::<WatchFrame>(watch_val.clone()) {
                if let Some(previews) = watch.preview {
                    let mut guard = watched_previews.lock().unwrap_or_else(|e| e.into_inner());
                    *guard = previews.into_iter().collect();
                    if let Some(m) = shared.session.media() {
                        m.watch_previews("", guard.clone());
                    }
                }
                if let Some(levels) = watch.levels {
                    let mut guard = watched_levels.lock().unwrap_or_else(|e| e.into_inner());
                    *guard = levels.into_iter().collect();
                }
            }
            if let Some(req_id) = val.get("id").and_then(Value::as_u64) {
                if let Ok(reply) = serde_json::to_vec(&json!({ "id": req_id, "ok": true })) {
                    let _ = out_tx.send((IPC_KIND_JSON, reply)).await;
                }
            }
            continue;
        }

        if let Some(cmd_val) = val.get("cmd") {
            let req_id = val.get("id").and_then(Value::as_u64);
            let session = Arc::clone(&shared.session);
            let reply_tx = out_tx.clone();
            let cmd_res = serde_json::from_value::<Command>(cmd_val.clone());

            // Spawn command execution so slow commands (e.g. pair_link) do not stall input/pushes.
            tokio::spawn(async move {
                let outcome = match cmd_res {
                    Ok(cmd) => session.run_command(cmd).await,
                    Err(_) => Err(AppFailure::of(FailureCode::Unknown)),
                };
                if let Some(id) = req_id {
                    let reply_val = match outcome {
                        Ok(()) => json!({ "id": id, "ok": true }),
                        Err(err) => json!({ "id": id, "error": err }),
                    };
                    if let Ok(bytes) = serde_json::to_vec(&reply_val) {
                        let _ = reply_tx.send((IPC_KIND_JSON, bytes)).await;
                    }
                }
            });
        }
    }

    push_task.abort();
    drop(out_tx);
    let _ = writer_task.await;
    Ok(())
}

fn schedule_orphan_shutdown(shared: Arc<IpcShared>, delay: Duration) {
    cancel_orphan_timer(&shared.orphan_timer);
    let shared_clone = Arc::clone(&shared);
    let handle = tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        if shared_clone.active_clients.load(Ordering::Acquire) == 0 {
            log::info!("no IPC clients connected for {:?}; shutting down", delay);
            shared_clone.session.shutdown_gracefully();
            let _ = shared_clone.stop_tx.send(true);
        }
    });
    let mut slot = shared
        .orphan_timer
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *slot = Some(handle);
}

fn cancel_orphan_timer(slot: &Mutex<Option<JoinHandle<()>>>) {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(handle) = guard.take() {
        handle.abort();
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn write_engine_json(dir: &Path, info: &EngineInfo) -> Result<(), CoreError> {
    fs::create_dir_all(dir)?;
    let data = serde_json::to_vec_pretty(info)?;
    let tmp = dir.join(format!("{ENGINE_JSON_FILE}.tmp"));
    {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        file.write_all(&data)?;
        file.sync_all()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&tmp, dir.join(ENGINE_JSON_FILE))?;
    Ok(())
}

fn remove_engine_json(dir: &Path) {
    let _ = fs::remove_file(dir.join(ENGINE_JSON_FILE));
}

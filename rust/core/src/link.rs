use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use crate::clock::{now_ms, Clock};
use crate::hub::HubEvent;
use crate::message::Message;
use crate::model::{ByeReason, DeviceId};
use crate::wire::{NoiseReader, NoiseWriter};

/// Maximum queued outbound messages per link before closing with `link_lost`.
pub const OUTBOUND_QUEUE_CAP: usize = 512;

/// Interval between keepalive `ping` frames in each direction.
pub const PING_INTERVAL: Duration = Duration::from_secs(2);

/// Maximum silence before declaring the link lost.
pub const PONG_TIMEOUT: Duration = Duration::from_secs(6);

/// Between pings while something plays by the clock of the other side.
const BRISK: Duration = Duration::from_millis(200);

/// What a link knows about the clock of the other side.
#[derive(Default)]
struct Times {
    clock: Mutex<Clock>,
    /// The number of the last ping, and when it went out.
    asked: Mutex<(u64, f64)>,
    /// Pings go out quickly until this time.
    brisk: Mutex<f64>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug)]
enum Outbound {
    Msg(Message),
    CloseWithBye(ByeReason),
}

/// Non-blocking handle to an active encrypted peer link.
#[derive(Clone)]
pub struct ActiveLink {
    pub generation: u64,
    tx: mpsc::Sender<Outbound>,
    shutdown: watch::Sender<bool>,
    times: Arc<Times>,
}

impl ActiveLink {
    /// What to add to [`now_ms`] to get the clock of the other side. `None` until it is known.
    pub fn offset(&self) -> Option<f64> {
        let c = lock(&self.times.clock);
        c.is_ready().then(|| c.offset())
    }

    /// Asks for the time more often during the next two seconds.
    pub fn watch_clock(&self) {
        *lock(&self.times.brisk) = now_ms() + 2_000.0;
    }

    /// Queues a message without waiting. If 512 messages are queued, closes the link (`link_lost`).
    pub fn send(&self, msg: Message) {
        match self.tx.try_send(Outbound::Msg(msg)) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                log::warn!("outbound queue full (512 messages); closing link with link_lost");
                let _ = self.shutdown.send(true);
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {}
        }
    }

    /// Sends a `bye` message and shuts down the link cleanly once flushed.
    pub fn close_with_bye(&self, reason: ByeReason) {
        if self.tx.try_send(Outbound::CloseWithBye(reason)).is_err() {
            let _ = self.shutdown.send(true);
        }
    }

    /// Immediately shuts down the link without sending a `bye` frame.
    pub fn close(&self) {
        let _ = self.shutdown.send(true);
    }
}

/// Spawns dedicated reader and writer tasks for an established encrypted peer connection.
pub fn spawn_link<F>(
    peer_id: DeviceId,
    generation: u64,
    mut reader: NoiseReader<OwnedReadHalf>,
    mut writer: NoiseWriter<OwnedWriteHalf>,
    events_tx: mpsc::Sender<HubEvent>,
    on_lost: F,
) -> ActiveLink
where
    F: Fn(&DeviceId, u64) + Send + Sync + 'static,
{
    let (out_tx, mut out_rx) = mpsc::channel::<Outbound>(OUTBOUND_QUEUE_CAP);
    let (shutdown_tx, mut shutdown_rx_reader) = watch::channel(false);
    let mut shutdown_rx_writer = shutdown_tx.subscribe();

    let started = Instant::now();
    let last_inbound_ms = Arc::new(AtomicU64::new(0));
    let lost_emitted = Arc::new(AtomicBool::new(false));
    let on_lost = Arc::new(on_lost);
    let times = Arc::new(Times::default());

    // Reader task
    {
        let peer_id = peer_id.clone();
        let out_tx = out_tx.clone();
        let shutdown_tx = shutdown_tx.clone();
        let last_inbound_ms = Arc::clone(&last_inbound_ms);
        let lost_emitted = Arc::clone(&lost_emitted);
        let on_lost = Arc::clone(&on_lost);
        let events_tx = events_tx.clone();
        let times = Arc::clone(&times);

        tokio::spawn(async move {
            loop {
                let msg = tokio::select! {
                    biased;
                    changed = shutdown_rx_reader.changed() => {
                        if changed.is_err() || *shutdown_rx_reader.borrow() {
                            break;
                        }
                        continue;
                    }
                    res = reader.read_message() => {
                        match res {
                            Ok(m) => m,
                            Err(err) => {
                                log::debug!("link reader closed for {}: {err}", peer_id);
                                break;
                            }
                        }
                    }
                };

                let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                last_inbound_ms.store(elapsed_ms, Ordering::Relaxed);

                match msg {
                    Message::Ping { n } => {
                        if let Err(mpsc::error::TrySendError::Full(_)) =
                            out_tx.try_send(Outbound::Msg(Message::Pong {
                                n,
                                at: Some(now_ms()),
                            }))
                        {
                            log::warn!("outbound queue full while replying pong; closing link");
                            break;
                        }
                    }
                    Message::Pong { n, at } => {
                        let back = now_ms();
                        let (asked, sent) = *lock(&times.asked);
                        if let (true, Some(at)) = (asked == n, at) {
                            lock(&times.clock).hear(sent, at, back);
                        }
                    }
                    Message::Bye { why } => {
                        let _ = events_tx
                            .send(HubEvent::Message(peer_id.clone(), Message::Bye { why }))
                            .await;
                        break;
                    }
                    other => {
                        if events_tx
                            .send(HubEvent::Message(peer_id.clone(), other))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }

            let _ = shutdown_tx.send(true);
            if !lost_emitted.swap(true, Ordering::AcqRel) {
                on_lost(&peer_id, generation);
                let _ = events_tx.send(HubEvent::Lost(peer_id)).await;
            }
        });
    }

    // Writer task
    {
        let peer_id = peer_id.clone();
        let shutdown_tx = shutdown_tx.clone();
        let last_inbound_ms = Arc::clone(&last_inbound_ms);
        let lost_emitted = Arc::clone(&lost_emitted);
        let on_lost = Arc::clone(&on_lost);
        let times = Arc::clone(&times);

        tokio::spawn(async move {
            let mut ping_ticker = tokio::time::interval(BRISK);
            ping_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            let mut last_ping = started;
            let mut ping_seq: u64 = 0;

            loop {
                tokio::select! {
                    biased;
                    changed = shutdown_rx_writer.changed() => {
                        if changed.is_err() || *shutdown_rx_writer.borrow() {
                            break;
                        }
                    }
                    maybe_out = out_rx.recv() => {
                        match maybe_out {
                            Some(Outbound::Msg(msg)) => {
                                if let Err(err) = writer.write_message(&msg).await {
                                    log::debug!("link writer failed for {}: {err}", peer_id);
                                    break;
                                }
                            }
                            Some(Outbound::CloseWithBye(why)) => {
                                let _ = writer.write_message(&Message::Bye { why }).await;
                                let _ = writer.shutdown().await;
                                break;
                            }
                            None => break,
                        }
                    }
                    _ = ping_ticker.tick() => {
                        let brisk = *lock(&times.brisk) > crate::clock::now_ms();
                        if !brisk && last_ping.elapsed() + BRISK / 2 < PING_INTERVAL {
                            continue;
                        }
                        last_ping = Instant::now();
                        let now_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                        let last_ms = last_inbound_ms.load(Ordering::Relaxed);
                        let timeout_ms = u64::try_from(PONG_TIMEOUT.as_millis()).unwrap_or(6_000);
                        if now_ms.saturating_sub(last_ms) >= timeout_ms {
                            log::debug!("keepalive timeout for {}", peer_id);
                            break;
                        }
                        ping_seq = ping_seq.saturating_add(1);
                        *lock(&times.asked) = (ping_seq, crate::clock::now_ms());
                        if let Err(err) = writer.write_message(&Message::Ping { n: ping_seq }).await {
                            log::debug!("ping write failed for {}: {err}", peer_id);
                            break;
                        }
                    }
                }
            }

            let _ = writer.shutdown().await;
            let _ = shutdown_tx.send(true);
            if !lost_emitted.swap(true, Ordering::AcqRel) {
                on_lost(&peer_id, generation);
                let _ = events_tx.send(HubEvent::Lost(peer_id)).await;
            }
        });
    }

    ActiveLink {
        generation,
        tx: out_tx,
        shutdown: shutdown_tx,
        times,
    }
}

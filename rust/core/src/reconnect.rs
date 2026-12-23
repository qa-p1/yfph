use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};

use crate::error::CoreError;

/// Reconnect backoff schedule in seconds: 0, 0.5, 1, 2, 4, then 5 repeatedly.
pub const BACKOFF_DELAYS: &[Duration] = &[
    Duration::ZERO,
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(5),
];

/// Stagger between launching parallel connection attempts across known addresses.
pub const ADDRESS_STAGGER: Duration = Duration::from_millis(150);

/// Returns the reconnect wait duration before the given zero-based attempt index.
pub fn backoff_delay(attempt: usize) -> Duration {
    BACKOFF_DELAYS
        .get(attempt)
        .copied()
        .unwrap_or(Duration::from_secs(5))
}

/// Races connection attempts across `addrs`, launching each address 150 ms after the previous,
/// returning the first attempt that succeeds and aborting the rest.
pub async fn race_connect<T, F, Fut>(
    addrs: Vec<SocketAddr>,
    attempt: F,
) -> Result<(SocketAddr, T), CoreError>
where
    T: Send + 'static,
    F: Fn(SocketAddr) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Result<T, CoreError>> + Send + 'static,
{
    if addrs.is_empty() {
        return Err(CoreError::NotFound);
    }

    let mut set = JoinSet::new();
    for (idx, addr) in addrs.into_iter().enumerate() {
        let attempt = attempt.clone();
        let delay = ADDRESS_STAGGER.saturating_mul(idx as u32);
        set.spawn(async move {
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            attempt(addr).await.map(|val| (addr, val))
        });
    }

    let mut last_err = CoreError::NotFound;
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(ok)) => {
                set.abort_all();
                return Ok(ok);
            }
            Ok(Err(err)) => {
                last_err = err;
            }
            Err(_) => {
                last_err = CoreError::LinkLost;
            }
        }
    }

    Err(last_err)
}

/// Manages automatic reconnection using the yfph backoff schedule, with instant `kick()`.
pub struct Reconnector {
    kick_tx: mpsc::UnboundedSender<()>,
    stop_tx: watch::Sender<bool>,
    handle: JoinHandle<()>,
}

impl Reconnector {
    /// Starts a reconnect loop invoking `connect_fn` until it returns `true`.
    /// Calling [`Self::kick`] retries immediately and resets the backoff schedule.
    pub fn start<F, Fut>(mut connect_fn: F) -> Self
    where
        F: FnMut() -> Fut + Send + 'static,
        Fut: Future<Output = bool> + Send + 'static,
    {
        let (kick_tx, mut kick_rx) = mpsc::unbounded_channel::<()>();
        let (stop_tx, mut stop_rx) = watch::channel(false);

        let handle = tokio::spawn(async move {
            let mut attempt: usize = 0;

            loop {
                if *stop_rx.borrow() {
                    break;
                }

                let delay = backoff_delay(attempt);
                if !delay.is_zero() {
                    let sleep = tokio::time::sleep(delay);
                    tokio::pin!(sleep);

                    tokio::select! {
                        biased;
                        changed = stop_rx.changed() => {
                            if changed.is_err() || *stop_rx.borrow() {
                                break;
                            }
                        }
                        kicked = kick_rx.recv() => {
                            if kicked.is_none() {
                                break;
                            }
                            while kick_rx.try_recv().is_ok() {}
                            attempt = 0;
                            continue;
                        }
                        () = &mut sleep => {}
                    }
                }

                // Coalesce any kicks that arrived before starting the attempt.
                while kick_rx.try_recv().is_ok() {}

                let connected = tokio::select! {
                    biased;
                    changed = stop_rx.changed() => {
                        if changed.is_err() || *stop_rx.borrow() {
                            break;
                        }
                        false
                    }
                    ok = connect_fn() => ok,
                };

                if connected {
                    attempt = 0;
                    // Stay idle until kicked again (e.g. link lost) or stopped.
                    tokio::select! {
                        biased;
                        changed = stop_rx.changed() => {
                            if changed.is_err() || *stop_rx.borrow() {
                                break;
                            }
                        }
                        kicked = kick_rx.recv() => {
                            if kicked.is_none() {
                                break;
                            }
                            while kick_rx.try_recv().is_ok() {}
                        }
                    }
                } else {
                    attempt = attempt.saturating_add(1);
                }
            }
        });

        Self {
            kick_tx,
            stop_tx,
            handle,
        }
    }

    /// Triggers an immediate reconnect attempt and resets the backoff schedule.
    pub fn kick(&self) {
        let _ = self.kick_tx.send(());
    }

    /// Stops the background reconnect loop.
    pub fn stop(&self) {
        let _ = self.stop_tx.send(true);
    }
}

impl Drop for Reconnector {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
        self.handle.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::{Arc, Mutex};
    use tokio::time::Instant;

    #[tokio::test(start_paused = true)]
    async fn backoff_delays_match_schedule() {
        let start = Instant::now();
        let timestamps = Arc::new(Mutex::new(Vec::<Duration>::new()));
        let (done_tx, mut done_rx) = mpsc::unbounded_channel();

        let ts_clone = Arc::clone(&timestamps);
        let reconnector = Reconnector::start(move || {
            let ts = Arc::clone(&ts_clone);
            let done = done_tx.clone();
            async move {
                let mut guard = ts.lock().unwrap_or_else(|e| e.into_inner());
                guard.push(start.elapsed());
                let count = guard.len();
                if count >= 7 {
                    let _ = done.send(());
                    true
                } else {
                    false
                }
            }
        });

        done_rx.recv().await.expect("completed 7 attempts");
        reconnector.stop();

        let recorded = timestamps.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(recorded.len(), 7);

        let deltas: Vec<Duration> = std::iter::once(recorded[0])
            .chain(recorded.windows(2).map(|w| w[1] - w[0]))
            .collect();
        assert_eq!(
            deltas,
            vec![
                Duration::ZERO,
                Duration::from_millis(500),
                Duration::from_secs(1),
                Duration::from_secs(2),
                Duration::from_secs(4),
                Duration::from_secs(5),
                Duration::from_secs(5),
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn kick_in_middle_connects_at_once_and_resets_delays() {
        let start = Instant::now();
        let timestamps = Arc::new(Mutex::new(Vec::<Duration>::new()));
        let (attempt_tx, mut attempt_rx) = mpsc::unbounded_channel();

        let ts_clone = Arc::clone(&timestamps);
        let reconnector = Reconnector::start(move || {
            let ts = Arc::clone(&ts_clone);
            let tx = attempt_tx.clone();
            async move {
                let elapsed = start.elapsed();
                let count = {
                    let mut guard = ts.lock().unwrap_or_else(|e| e.into_inner());
                    guard.push(elapsed);
                    guard.len()
                };
                let _ = tx.send((count, elapsed));
                count >= 6
            }
        });

        // Wait for attempts 1..=4 (at 0s, 0.5s, 1.5s, 3.5s) -> now sleeping for 4s.
        let mut fourth_at = Duration::ZERO;
        for _ in 0..4 {
            let (_, t) = attempt_rx.recv().await.expect("attempt");
            fourth_at = t;
        }
        assert_eq!(fourth_at, Duration::from_millis(3500));

        // Advance 1s into the 4s sleep, then kick.
        tokio::time::sleep(Duration::from_secs(1)).await;
        reconnector.kick();

        // Attempt 5 should happen right away at 4.5s (not 7.5s).
        let (n5, t5) = attempt_rx.recv().await.expect("kicked attempt");
        assert_eq!(n5, 5);
        assert_eq!(t5, Duration::from_millis(4500));

        // Because delays reset, attempt 6 runs after 500ms at 5.0s.
        let (n6, t6) = attempt_rx.recv().await.expect("reset delay attempt");
        assert_eq!(n6, 6);
        assert_eq!(t6, Duration::from_millis(5000));

        reconnector.stop();
    }

    #[tokio::test(start_paused = true)]
    async fn one_dead_and_one_good_address_connects_under_one_second() {
        let dead = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1)), 47110);
        let good = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 47110);
        let start = Instant::now();

        let (winner, val) = race_connect(vec![dead, good], move |addr| async move {
            if addr == dead {
                std::future::pending::<Result<&'static str, CoreError>>().await
            } else {
                Ok("connected")
            }
        })
        .await
        .expect("good address must win");

        assert_eq!(winner, good);
        assert_eq!(val, "connected");
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "elapsed {:?} exceeded 1s",
            start.elapsed()
        );
    }
}

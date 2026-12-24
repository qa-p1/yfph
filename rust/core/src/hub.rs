use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch, Semaphore};

use crate::error::CoreError;
use crate::handshake::{
    build_handshake, exchange_hello, initiate_code, initiate_link, initiate_qr, link_prologue,
    pair_prologue, read_init_frame, run_noise_handshake, CodeExchange, EstablishedLink,
    HandshakeMode, HANDSHAKE_TIMEOUT, MAX_UNFINISHED_HANDSHAKES,
};
use crate::identity::Identity;
use crate::link::{spawn_link, ActiveLink};
use crate::message::Message;
use crate::model::{ByeReason, DeviceId, DeviceKind, FoundDevice, Me, RoleId};
use crate::offer::{local_addrs, Offer, TUNNEL};
use crate::reconnect::race_connect;
use crate::trust::{TrustStore, Trusted};
use crate::wire::{read_raw_frame, write_raw_frame, MAX_HANDSHAKE_FRAME};

const DEFAULT_PORT: u16 = 47110;
const EVENT_CHANNEL_CAP: usize = 256;

/// Configuration used to construct a [`Hub`].
#[derive(Debug, Clone)]
pub struct HubConfig {
    pub dir: PathBuf,
    pub me: Me,
    pub key: Option<[u8; 32]>,
    pub port: Option<u16>,
    pub ask: bool,
}

/// Which way to a trusted device is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Prefer {
    /// The cable when there is one, else the network.
    #[default]
    Auto,
    Cable,
    Wifi,
}

impl Prefer {
    /// The value of the `prefer` setting.
    pub fn from_setting(v: Option<&str>) -> Self {
        match v {
            Some("cable") => Self::Cable,
            Some("wifi") => Self::Wifi,
            _ => Self::Auto,
        }
    }

    /// The addresses to try, the best first.
    pub fn sort(self, mut to: Vec<SocketAddr>, nets: &[[u8; 3]]) -> Vec<SocketAddr> {
        let cable = |a: &SocketAddr| crate::offer::over_cable(a.ip(), nets);
        match self {
            Self::Auto => to.sort_by_key(|a| !cable(a)),
            Self::Cable => to.retain(cable),
            Self::Wifi => to.retain(|a| !cable(a)),
        }
        to
    }
}

/// Events emitted by [`Hub`] as peers connect, disconnect, pair, and exchange messages.
#[derive(Debug, Clone, PartialEq)]
pub enum HubEvent {
    Linked(DeviceId),
    Lost(DeviceId),
    Message(DeviceId, Message),
    OfferUsed(DeviceId),
}

struct ActiveOffer {
    offer: Offer,
    wrong_attempts: u8,
}

struct HubInner {
    identity: Identity,
    trust: TrustStore,
    ask: bool,
    configured_port: Option<u16>,
    bound_port: AtomicU16,
    next_gen: AtomicU64,
    events_tx: mpsc::Sender<HubEvent>,
    links: Mutex<HashMap<DeviceId, ActiveLink>>,
    offer: Mutex<Option<ActiveOffer>>,
    unfinished_sem: Arc<Semaphore>,
    pairing_sem: Arc<Semaphore>,
    listener_stop: Mutex<Option<watch::Sender<bool>>>,
    prefer: Mutex<Prefer>,
    /// What each device said it can do when it was last here.
    can: Mutex<HashMap<DeviceId, Vec<RoleId>>>,
    /// The address at the other end of each link.
    at: Mutex<HashMap<DeviceId, IpAddr>>,
}

/// Manages this device's identity, trust store, pairing offers, listener, and encrypted peer links.
pub struct Hub {
    inner: Arc<HubInner>,
}

impl Hub {
    /// Creates a new [`Hub`] and its event receiver.
    pub async fn new(cfg: HubConfig) -> Result<(Hub, mpsc::Receiver<HubEvent>), CoreError> {
        let identity = match cfg.key {
            Some(key) => Identity::from_key(key, cfg.me),
            None => Identity::load_or_create_with_me(&cfg.dir, cfg.me)?,
        };
        let trust = TrustStore::open(&cfg.dir)?;
        let (events_tx, events_rx) = mpsc::channel(EVENT_CHANNEL_CAP);

        let inner = Arc::new(HubInner {
            identity,
            trust,
            ask: cfg.ask,
            prefer: Mutex::default(),
            can: Mutex::default(),
            at: Mutex::default(),
            configured_port: cfg.port,
            bound_port: AtomicU16::new(0),
            next_gen: AtomicU64::new(1),
            events_tx,
            links: Mutex::new(HashMap::new()),
            offer: Mutex::new(None),
            unfinished_sem: Arc::new(Semaphore::new(MAX_UNFINISHED_HANDSHAKES)),
            pairing_sem: Arc::new(Semaphore::new(1)),
            listener_stop: Mutex::new(None),
        });

        Ok((Hub { inner }, events_rx))
    }

    /// Starts listening for incoming connections on TCP 47110 (or configured/ephemeral port).
    pub async fn listen(&self) -> Result<u16, CoreError> {
        let listener = match self.inner.configured_port {
            Some(port) => TcpListener::bind(("0.0.0.0", port)).await?,
            None => match TcpListener::bind(("0.0.0.0", DEFAULT_PORT)).await {
                Ok(l) => l,
                Err(_) => TcpListener::bind(("0.0.0.0", 0)).await?,
            },
        };
        let port = listener.local_addr()?.port();
        self.inner.bound_port.store(port, Ordering::Relaxed);

        let (stop_tx, mut stop_rx) = watch::channel(false);
        {
            let mut guard = self
                .inner
                .listener_stop
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(prev) = guard.replace(stop_tx) {
                let _ = prev.send(true);
            }
        }

        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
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
                            Ok((stream, peer_addr)) => {
                                let Ok(permit) = Arc::clone(&inner.unfinished_sem).try_acquire_owned() else {
                                    log::debug!("rejecting incoming connection: 8 unfinished handshakes in flight");
                                    drop(stream);
                                    continue;
                                };
                                let inner_conn = Arc::clone(&inner);
                                tokio::spawn(async move {
                                    let _permit = permit;
                                    match tokio::time::timeout(
                                        HANDSHAKE_TIMEOUT,
                                        handle_incoming(inner_conn, stream, peer_addr),
                                    )
                                    .await
                                    {
                                        Ok(Ok(())) => {}
                                        Ok(Err(err)) => {
                                            log::debug!("incoming handshake closed: {err}");
                                        }
                                        Err(_) => {
                                            log::debug!("incoming handshake timed out");
                                        }
                                    }
                                });
                            }
                            Err(err) => {
                                log::warn!("listener accept error: {err}");
                            }
                        }
                    }
                }
            }
        });

        Ok(port)
    }

    /// Generates and activates a fresh 5-minute pairing offer.
    pub fn make_offer(&self) -> Offer {
        let mut addrs = local_addrs();
        if addrs.is_empty() {
            addrs.push(IpAddr::V4(Ipv4Addr::LOCALHOST));
        }
        let port = self.effective_port();
        let offer = Offer::new(
            self.inner.identity.me(),
            self.inner.identity.public(),
            addrs,
            port,
            now_unix_secs(),
        );
        self.set_offer(offer.clone());
        offer
    }

    /// Replaces the currently active pairing offer with a caller-supplied one.
    pub fn set_offer(&self, offer: Offer) {
        let mut guard = self.inner.offer.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(ActiveOffer {
            offer,
            wrong_attempts: 0,
        });
    }

    /// Returns a snapshot of the currently active pairing offer, if any.
    pub fn current_offer(&self) -> Option<Offer> {
        let guard = self.inner.offer.lock().unwrap_or_else(|e| e.into_inner());
        guard.as_ref().map(|a| a.offer.clone())
    }

    /// Drops any active pairing offer so no further pairing attempts succeed.
    pub fn drop_offer(&self) {
        let mut guard = self.inner.offer.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    /// Pairs with a computer by scanning its QR link.
    pub async fn pair_link(&self, link: &str) -> Result<DeviceId, CoreError> {
        let offer = Offer::parse(link, now_unix_secs())?;
        let mut targets: Vec<SocketAddr> = offer
            .addrs
            .iter()
            .map(|ip| SocketAddr::new(*ip, offer.port))
            .collect();
        targets.splice(0..0, self.tunnel().await);
        if targets.is_empty() {
            return Err(CoreError::NotFound);
        }

        let identity = self.inner.identity.clone();
        let session = offer.session.clone();
        let secret = *offer.secret();
        let expected_pk = offer.public_key;

        let (winner, established) = race_connect(targets, move |addr| {
            let identity = identity.clone();
            let session = session.clone();
            async move {
                let res = tokio::time::timeout(HANDSHAKE_TIMEOUT, async move {
                    let stream = TcpStream::connect(addr).await?;
                    initiate_qr(stream, &identity, &session, &secret, &expected_pk).await
                })
                .await;
                match res {
                    Ok(inner) => inner,
                    Err(_) => Err(CoreError::LinkLost),
                }
            }
        })
        .await?;

        let mut addr_strings = kept_address(winner);
        for ip in &offer.addrs {
            let s = ip.to_string();
            if !addr_strings.contains(&s) {
                addr_strings.push(s);
            }
        }

        let peer_id = finalize_link(
            &self.inner,
            established,
            addr_strings,
            offer.port,
            true,
            false,
            winner.ip(),
        )
        .await;
        Ok(peer_id)
    }

    /// Pairs with a discovered computer using its 6-digit code.
    pub async fn pair_code(&self, at: &FoundDevice, code: &str) -> Result<DeviceId, CoreError> {
        let session = at
            .session
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or(CoreError::Refused)?
            .to_owned();
        let targets = parse_socket_addrs(&at.addresses, at.port);
        if targets.is_empty() {
            return Err(CoreError::NotFound);
        }

        let identity = self.inner.identity.clone();
        let code = code.to_owned();

        let (winner, established) = race_connect(targets, move |addr| {
            let identity = identity.clone();
            let session = session.clone();
            let code = code.clone();
            async move {
                let res = tokio::time::timeout(HANDSHAKE_TIMEOUT, async move {
                    let stream = TcpStream::connect(addr).await?;
                    initiate_code(stream, &identity, &session, &code).await
                })
                .await;
                match res {
                    Ok(inner) => inner,
                    Err(_) => Err(CoreError::LinkLost),
                }
            }
        })
        .await?;

        let mut addr_strings = kept_address(winner);
        for a in &at.addresses {
            if !addr_strings.contains(a) {
                addr_strings.push(a.clone());
            }
        }

        let peer_id = finalize_link(
            &self.inner,
            established,
            addr_strings,
            at.port,
            true,
            false,
            winner.ip(),
        )
        .await;
        Ok(peer_id)
    }

    /// The way over a cable with USB debugging, when it is open.
    async fn tunnel(&self) -> Option<SocketAddr> {
        if self.inner.identity.me().kind != DeviceKind::Android {
            return None;
        }
        let there = TcpStream::connect(TUNNEL);
        let there = tokio::time::timeout(Duration::from_millis(200), there).await;
        matches!(there, Ok(Ok(_))).then_some(TUNNEL)
    }

    /// Whether the link to a device goes over a cable.
    pub fn over_cable(&self, id: &DeviceId) -> bool {
        let at = self.inner.at.lock().unwrap_or_else(|e| e.into_inner());
        at.get(id)
            .is_some_and(|ip| crate::offer::over_cable(*ip, &crate::offer::cable_nets()))
    }

    /// Which way [`Hub::connect`] takes from now on.
    pub fn set_prefer(&self, p: Prefer) {
        *self.inner.prefer.lock().unwrap_or_else(|e| e.into_inner()) = p;
    }

    /// Reconnects to an already trusted device without needing a pairing offer.
    pub async fn connect(&self, id: &DeviceId) -> Result<(), CoreError> {
        let trusted = self.inner.trust.get(id).ok_or(CoreError::NotFound)?;
        let prefer = *self.inner.prefer.lock().unwrap_or_else(|e| e.into_inner());
        let mut targets = prefer.sort(
            parse_socket_addrs(&trusted.last_addresses, trusted.port),
            &crate::offer::cable_nets(),
        );
        if prefer != Prefer::Wifi {
            targets.splice(0..0, self.tunnel().await);
        }
        if targets.is_empty() {
            return Err(CoreError::NotFound);
        }

        let identity = self.inner.identity.clone();
        let expected_pk = trusted.public_key;

        let (winner, established) = race_connect(targets, move |addr| {
            let identity = identity.clone();
            async move {
                let res = tokio::time::timeout(HANDSHAKE_TIMEOUT, async move {
                    let stream = TcpStream::connect(addr).await?;
                    initiate_link(stream, &identity, &expected_pk).await
                })
                .await;
                match res {
                    Ok(inner) => inner,
                    Err(_) => Err(CoreError::LinkLost),
                }
            }
        })
        .await?;

        let mut addr_strings = kept_address(winner);
        for a in &trusted.last_addresses {
            if !addr_strings.contains(a) {
                addr_strings.push(a.clone());
            }
        }

        let _ = finalize_link(
            &self.inner,
            established,
            addr_strings,
            trusted.port,
            true,
            false,
            winner.ip(),
        )
        .await;
        Ok(())
    }

    /// Queues a message for `to` without blocking. Drops the link if 512 messages back up.
    pub fn send(&self, to: &DeviceId, m: Message) {
        let link = {
            let guard = self.inner.links.lock().unwrap_or_else(|e| e.into_inner());
            guard.get(to).cloned()
        };
        if let Some(active) = link {
            active.send(m);
        }
    }

    /// Whether a link to it is open right now.
    pub fn is_linked(&self, id: &DeviceId) -> bool {
        let g = self.inner.links.lock().unwrap_or_else(|e| e.into_inner());
        g.contains_key(id)
    }

    /// What a device said it can do, when it was here since the start.
    pub fn can_of(&self, id: &DeviceId) -> Vec<RoleId> {
        let can = self.inner.can.lock().unwrap_or_else(|e| e.into_inner());
        can.get(id).cloned().unwrap_or_default()
    }

    /// What to add to [`crate::clock::now_ms`] to get the time on the clock of `id`.
    pub fn clock_offset(&self, id: &DeviceId) -> Option<f64> {
        let g = self.inner.links.lock().unwrap_or_else(|e| e.into_inner());
        g.get(id)?.offset()
    }

    /// Follows the clock of `id` closely for a moment. For as long as sound is played by it.
    pub fn watch_clock(&self, id: &DeviceId) {
        let g = self.inner.links.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(l) = g.get(id) {
            l.watch_clock();
        }
    }

    /// Removes `id` from the trust store, sends `bye (forgotten)`, and closes any active link.
    pub fn forget(&self, id: &DeviceId) {
        self.inner.trust.remove(id);
        let removed = {
            let mut guard = self.inner.links.lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(id)
        };
        if let Some(active) = removed {
            active.close_with_bye(ByeReason::Forgotten);
        }
    }

    /// Drops the connection to `id` without a goodbye, like a lost network does.
    pub fn cut(&self, id: &DeviceId) {
        let link = {
            let guard = self.inner.links.lock().unwrap_or_else(|e| e.into_inner());
            guard.get(id).cloned()
        };
        if let Some(link) = link {
            link.close();
        }
    }

    /// Returns this device's [`Identity`].
    pub fn identity(&self) -> &Identity {
        &self.inner.identity
    }

    /// Returns this device's [`TrustStore`].
    pub fn trust_store(&self) -> &TrustStore {
        &self.inner.trust
    }

    /// Returns the port the listener is currently bound to, or 0 if not listening.
    pub fn local_port(&self) -> u16 {
        self.inner.bound_port.load(Ordering::Relaxed)
    }

    fn effective_port(&self) -> u16 {
        let bound = self.local_port();
        if bound != 0 {
            bound
        } else {
            self.inner.configured_port.unwrap_or(DEFAULT_PORT)
        }
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        let stop = {
            let mut guard = self
                .inner
                .listener_stop
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            guard.take()
        };
        if let Some(tx) = stop {
            let _ = tx.send(true);
        }
        let links: Vec<ActiveLink> = {
            let mut guard = self.inner.links.lock().unwrap_or_else(|e| e.into_inner());
            guard.drain().map(|(_, v)| v).collect()
        };
        for link in links {
            link.close();
        }
    }
}

async fn handle_incoming(
    inner: Arc<HubInner>,
    mut stream: TcpStream,
    peer_addr: SocketAddr,
) -> Result<(), CoreError> {
    stream.set_nodelay(true)?;
    let init = read_init_frame(&mut stream).await?;

    match init.mode {
        HandshakeMode::Qr => {
            let _pair_permit = inner
                .pairing_sem
                .acquire()
                .await
                .map_err(|_| CoreError::Refused)?;

            let offer = active_offer_matching(&inner, &init.s)?;
            let prologue = pair_prologue(&init.s);
            let hs = build_handshake(
                inner.identity.private(),
                Some(offer.secret()),
                &prologue,
                false,
            )?;
            let (transport, remote_static) = run_noise_handshake(&mut stream, hs).await?;
            let established =
                exchange_hello(stream, transport, &inner.identity, remote_static).await?;

            if !consume_offer_if_matching(&inner, &init.s) {
                return Err(CoreError::Refused);
            }

            let save_trust = !inner.ask;
            let _ = finalize_link(
                &inner,
                established,
                vec![peer_addr.ip().to_string()],
                DEFAULT_PORT,
                save_trust,
                true,
                peer_addr.ip(),
            )
            .await;
            Ok(())
        }
        HandshakeMode::Code => {
            let _pair_permit = inner
                .pairing_sem
                .acquire()
                .await
                .map_err(|_| CoreError::Refused)?;

            let offer = active_offer_matching(&inner, &init.s)?;
            let msg_a = read_raw_frame(&mut stream, MAX_HANDSHAKE_FRAME).await?;
            let (spake, msg_b) = CodeExchange::start(offer.code(), &init.s, false);
            write_raw_frame(&mut stream, &msg_b).await?;

            let Some(psk) = spake.finish(&msg_a) else {
                record_wrong_code(&inner, &init.s);
                return Err(CoreError::WrongCode);
            };

            let prologue = pair_prologue(&init.s);
            let hs = build_handshake(inner.identity.private(), Some(&psk), &prologue, false)?;
            let (transport, remote_static) = match run_noise_handshake(&mut stream, hs).await {
                Ok(v) => v,
                Err(_) => {
                    record_wrong_code(&inner, &init.s);
                    return Err(CoreError::WrongCode);
                }
            };

            let established =
                exchange_hello(stream, transport, &inner.identity, remote_static).await?;

            if !consume_offer_if_matching(&inner, &init.s) {
                return Err(CoreError::Refused);
            }

            let save_trust = !inner.ask;
            let _ = finalize_link(
                &inner,
                established,
                vec![peer_addr.ip().to_string()],
                DEFAULT_PORT,
                save_trust,
                true,
                peer_addr.ip(),
            )
            .await;
            Ok(())
        }
        HandshakeMode::Link => {
            let hs = build_handshake(inner.identity.private(), None, link_prologue(), false)?;
            let (transport, remote_static) = run_noise_handshake(&mut stream, hs).await?;

            let Some(existing) = inner.trust.by_key(&remote_static) else {
                log::debug!("closing link-mode connection from untrusted key");
                return Err(CoreError::Refused);
            };

            let established =
                exchange_hello(stream, transport, &inner.identity, remote_static).await?;

            let mut addrs = existing.last_addresses.clone();
            let ip_str = peer_addr.ip().to_string();
            if !addrs.contains(&ip_str) {
                addrs.insert(0, ip_str);
            }

            let _ = finalize_link(
                &inner,
                established,
                addrs,
                existing.port,
                true,
                false,
                peer_addr.ip(),
            )
            .await;
            Ok(())
        }
    }
}

fn active_offer_matching(inner: &HubInner, session: &str) -> Result<Offer, CoreError> {
    let guard = inner.offer.lock().unwrap_or_else(|e| e.into_inner());
    let Some(active) = guard.as_ref() else {
        return Err(CoreError::Refused);
    };
    if active.offer.session != session {
        return Err(CoreError::Refused);
    }
    if active.offer.is_expired(now_unix_secs()) {
        return Err(CoreError::OldCode);
    }
    Ok(active.offer.clone())
}

fn consume_offer_if_matching(inner: &HubInner, session: &str) -> bool {
    let mut guard = inner.offer.lock().unwrap_or_else(|e| e.into_inner());
    if guard
        .as_ref()
        .is_some_and(|active| active.offer.session == session)
    {
        *guard = None;
        true
    } else {
        false
    }
}

fn record_wrong_code(inner: &HubInner, session: &str) {
    let mut guard = inner.offer.lock().unwrap_or_else(|e| e.into_inner());
    let Some(active) = guard.as_mut() else {
        return;
    };
    if active.offer.session != session {
        return;
    }
    active.wrong_attempts = active.wrong_attempts.saturating_add(1);
    if active.wrong_attempts >= 3 {
        let old_code = active.offer.code().to_owned();
        let addrs = active.offer.addrs.clone();
        let port = active.offer.port;
        let now = now_unix_secs();
        let mut replacement = Offer::new(
            inner.identity.me(),
            inner.identity.public(),
            addrs.clone(),
            port,
            now,
        );
        while replacement.code() == old_code {
            replacement = Offer::new(
                inner.identity.me(),
                inner.identity.public(),
                addrs.clone(),
                port,
                now,
            );
        }
        active.offer = replacement;
        active.wrong_attempts = 0;
        log::info!("replaced pairing offer after 3 wrong code attempts");
    }
}

async fn finalize_link(
    inner: &Arc<HubInner>,
    established: EstablishedLink,
    addrs: Vec<String>,
    port: u16,
    save_trust: bool,
    emit_offer_used: bool,
    at: IpAddr,
) -> DeviceId {
    let peer_id = established.peer.id.clone();
    inner
        .at
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(peer_id.clone(), at);

    if save_trust {
        let trusted = Trusted {
            id: peer_id.clone(),
            name: established.peer.name.clone(),
            kind: established.peer.kind,
            public_key: established.remote_static,
            last_addresses: addrs,
            port,
            last_seen: Some(now_unix_secs().to_string()),
        };
        inner.trust.add(trusted);
    }

    inner
        .can
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(peer_id.clone(), established.peer.can.clone());

    let generation = inner.next_gen.fetch_add(1, Ordering::Relaxed);
    let inner_lost = Arc::clone(inner);
    let active = spawn_link(
        peer_id.clone(),
        generation,
        established.reader,
        established.writer,
        inner.events_tx.clone(),
        move |id, gen_id| {
            let mut guard = inner_lost.links.lock().unwrap_or_else(|e| e.into_inner());
            if guard.get(id).is_some_and(|l| l.generation == gen_id) {
                guard.remove(id);
            }
        },
    );

    let prev = {
        let mut guard = inner.links.lock().unwrap_or_else(|e| e.into_inner());
        guard.insert(peer_id.clone(), active)
    };
    if let Some(old) = prev {
        old.close();
    }

    if emit_offer_used {
        let _ = inner
            .events_tx
            .send(HubEvent::OfferUsed(peer_id.clone()))
            .await;
    }
    let _ = inner
        .events_tx
        .send(HubEvent::Linked(peer_id.clone()))
        .await;

    peer_id
}

/// The address that worked, to be tried first the next time. The cable is always looked for anyway.
fn kept_address(a: SocketAddr) -> Vec<String> {
    if a == TUNNEL {
        return Vec::new();
    }
    vec![a.ip().to_string()]
}

fn parse_socket_addrs(raw: &[String], port: u16) -> Vec<SocketAddr> {
    raw.iter()
        .filter_map(|s| s.parse::<IpAddr>().ok().map(|ip| SocketAddr::new(ip, port)))
        .collect()
}

pub(crate) fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cable_goes_first_and_each_way_can_be_the_only_one() {
        let at = |s: &str| s.parse::<SocketAddr>().expect("address");
        let (wifi, cable) = (at("192.168.1.10:47100"), at("192.168.42.129:47100"));
        let nets = [[192, 168, 42]];
        let all = vec![wifi, cable];
        assert_eq!(
            Prefer::from_setting(None).sort(all.clone(), &nets),
            [cable, wifi]
        );
        assert_eq!(
            Prefer::from_setting(Some("cable")).sort(all.clone(), &nets),
            [cable]
        );
        assert_eq!(Prefer::from_setting(Some("wifi")).sort(all, &nets), [wifi]);
    }
}

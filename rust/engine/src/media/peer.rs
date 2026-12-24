//! One WebRTC connection to a phone, straight over the local network.
//!
//! A `Peer` owns the ICE, DTLS and RTP state on its own task. Set-up messages (`rtc.*`) travel
//! over the encrypted link; there are no servers. Whoever sends the media makes the offer, and
//! every offer starts a new connection.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use str0m::bwe::{Bitrate, BweKind};
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::format::Codec;
use str0m::media::{Direction, KeyframeRequestKind, MediaKind, MediaTime, Mid, Pt};
use str0m::net::{Protocol, Receive, TcpType};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::mpsc;
use yfph_core::message::Message;

use crate::media::codec::VideoCodec;
use crate::media::MediaError;

/// Biggest key picture we wait for, in packets. 4K needs about a thousand.
const REORDER_VIDEO: usize = 1_500;
const SOCKET_BUFFER: usize = 4 * 1024 * 1024;
const START_BITRATE: u64 = 8_000_000;
const MOST_SEND_WAIT: Duration = Duration::from_millis(5);

/// A picture as it came over the network.
#[derive(Debug, Clone)]
pub struct EncodedVideo {
    pub codec: VideoCodec,
    pub data: Arc<[u8]>,
    pub key: bool,
    /// False when something before it was lost.
    pub contiguous: bool,
    /// Clockwise turn needed to stand upright.
    pub rotation: u16,
    pub arrived: Instant,
}

/// A sound packet as it came over the network, on a 48 kHz clock.
#[derive(Debug, Clone)]
pub struct EncodedSound {
    pub data: Arc<[u8]>,
    pub rtp: u64,
    pub stereo: bool,
}

#[derive(Debug)]
pub enum PeerEvent {
    Connected,
    /// Nothing arrives any more. The connection may still come back by itself.
    Interrupted,
    Video(EncodedVideo),
    Sound(EncodedSound),
    Data(Vec<u8>),
    /// The data channel is ready for `send_data`.
    DataOpen,
    /// The phone needs a full picture.
    WantsKey,
    /// What the network can carry, in bits a second.
    Room(u64),
    Closed,
}

enum Cmd {
    Remote(Message),
    Video {
        data: Vec<u8>,
        at: Duration,
        taken: Instant,
    },
    Sound {
        data: Vec<u8>,
        rtp: u64,
    },
    Data(Vec<u8>),
    AskKey,
    Close,
}

/// What this side sends.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sends {
    pub video: bool,
    pub sound: bool,
    pub data: bool,
    /// The most the video may use, in bits a second.
    pub most: u64,
}

/// Opens a port on the phones that hang on a cable with USB debugging, so that they need no shared network. False when
/// there is no such phone.
pub type CableHook = Arc<dyn Fn(u16) -> bool + Send + Sync>;

#[derive(Clone, Default)]
pub struct PeerOptions {
    /// Also offer this computer's own address. Only for tests on one machine.
    pub loopback: bool,
    pub cable: Option<CableHook>,
}

/// Handle to a running connection. Dropping it closes the connection.
pub struct Peer {
    stream: String,
    /// Which offer this connection came from.
    of: String,
    cmd: mpsc::UnboundedSender<Cmd>,
}

impl Peer {
    /// Answers `offer` and starts receiving.
    pub async fn answer(
        stream: &str,
        offer: &str,
        out: mpsc::Sender<Message>,
        opts: PeerOptions,
    ) -> Result<(Self, mpsc::Receiver<PeerEvent>), MediaError> {
        let of = id_of(offer);
        let offer =
            SdpOffer::from_sdp_string(offer).map_err(|e| MediaError::Negotiation(e.to_string()))?;
        let mut rtc = build_rtc(None);
        let net = Net::open(&mut rtc, &opts).await?;
        let answer = rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(|e| MediaError::Negotiation(e.to_string()))?;
        let _ = out
            .send(Message::RtcAnswer {
                s: stream.to_owned(),
                sdp: start_fast(&answer.to_sdp_string()),
                of: Some(of.clone()),
            })
            .await;
        Ok(Self::spawn(
            stream,
            of,
            rtc,
            net,
            out,
            None,
            Lines::default(),
        ))
    }

    /// Makes an offer and starts sending once the phone has answered.
    pub async fn offer(
        stream: &str,
        sends: Sends,
        out: mpsc::Sender<Message>,
        opts: PeerOptions,
    ) -> Result<(Self, mpsc::Receiver<PeerEvent>), MediaError> {
        let mut rtc = build_rtc(sends.video.then_some(sends.most.max(1_000_000)));
        let net = Net::open(&mut rtc, &opts).await?;
        let mut lines = Lines::default();
        let mut api = rtc.sdp_api();
        if sends.video {
            lines.video = Some(api.add_media(
                MediaKind::Video,
                Direction::SendOnly,
                Some("yfph".to_owned()),
                None,
                None,
            ));
        }
        if sends.sound {
            lines.sound = Some(api.add_media(
                MediaKind::Audio,
                Direction::SendOnly,
                Some("yfph".to_owned()),
                None,
                None,
            ));
        }
        if sends.data {
            api.add_channel_with_config(ChannelConfig {
                label: "yfph".to_owned(),
                ordered: false,
                reliability: Reliability::MaxRetransmits { retransmits: 0 },
                ..Default::default()
            });
        }
        let (offer, pending) = api
            .apply()
            .ok_or_else(|| MediaError::InvalidConfig("nothing to send".to_owned()))?;
        let sdp = offer.to_sdp_string();
        let of = id_of(&sdp);
        let _ = out
            .send(Message::RtcOffer {
                s: stream.to_owned(),
                sdp,
            })
            .await;
        Ok(Self::spawn(stream, of, rtc, net, out, Some(pending), lines))
    }

    fn spawn(
        stream: &str,
        of: String,
        rtc: Rtc,
        net: Net,
        out: mpsc::Sender<Message>,
        pending: Option<SdpPendingOffer>,
        lines: Lines,
    ) -> (Self, mpsc::Receiver<PeerEvent>) {
        let (cmd, cmd_rx) = mpsc::unbounded_channel();
        let (events, events_rx) = mpsc::channel(512);
        let task = Task {
            stream: stream.to_owned(),
            of: of.clone(),
            rtc,
            net,
            out,
            events,
            pending,
            lines,
            channel: None,
            early: Vec::new(),
            open: false,
            hello: Vec::new(),
            dbg: Arc::default(),
        };
        tokio::spawn(task.run(cmd_rx));
        (
            Self {
                stream: stream.to_owned(),
                of,
                cmd,
            },
            events_rx,
        )
    }

    pub fn stream(&self) -> &str {
        &self.stream
    }

    /// Hands over `rtc.answer`, `rtc.ice` or `rtc.close` for this stream.
    pub fn on_message(&self, m: Message) {
        if self.is_mine(&m) {
            let _ = self.cmd.send(Cmd::Remote(m));
        }
    }

    /// Whether a message is about this connection and not about an older one of the same stream.
    pub fn is_mine(&self, m: &Message) -> bool {
        match m {
            Message::RtcAnswer { of: Some(of), .. } | Message::RtcClose { of: Some(of), .. } => {
                *of == self.of
            }
            _ => true,
        }
    }

    pub fn send_video(&self, data: Vec<u8>, at: Duration, taken: Instant) {
        let _ = self.cmd.send(Cmd::Video { data, at, taken });
    }

    /// `rtp` counts samples at 48 kHz.
    pub fn send_sound(&self, data: Vec<u8>, rtp: u64) {
        let _ = self.cmd.send(Cmd::Sound { data, rtp });
    }

    pub fn send_data(&self, data: Vec<u8>) {
        let _ = self.cmd.send(Cmd::Data(data));
    }

    /// Asks the phone for a full picture.
    pub fn ask_key(&self) {
        let _ = self.cmd.send(Cmd::AskKey);
    }

    pub fn close(&self) {
        let _ = self.cmd.send(Cmd::Close);
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        self.close();
    }
}

/// The name of an offer: its first `ice-ufrag`, which is new every time.
fn id_of(offer: &str) -> String {
    let mut lines = offer.lines();
    lines
        .find_map(|l| l.trim().strip_prefix("a=ice-ufrag:"))
        .unwrap_or_default()
        .to_owned()
}

fn build_rtc(send_up_to: Option<u64>) -> Rtc {
    let mut cfg = Rtc::builder()
        .set_reordering_size_video(REORDER_VIDEO)
        .set_reordering_size_audio(4)
        .set_reordering_timeout_audio(Some(Duration::from_millis(60)))
        .set_send_buffer_video(3_000)
        .clear_codecs()
        .enable_opus(true, false);
    // Level 5.2, so that a phone does not hold back at 720p.
    for (pt, rtx, mode1, profile) in [
        (108, 109, true, 0x42_e0_34),
        (127, 121, true, 0x42_00_34),
        (114, 115, true, 0x64_00_34),
        (123, 119, true, 0x4d_00_34),
        (124, 120, false, 0x42_e0_34),
    ] {
        cfg.codec_config()
            .add_h264(Pt::from(pt), Some(Pt::from(rtx)), mode1, profile);
    }
    cfg = cfg.enable_vp8(true);
    if let Some(most) = send_up_to {
        cfg = cfg.enable_bwe(Some(Bitrate::bps(START_BITRATE.min(most))));
    }
    let mut rtc = cfg.build(Instant::now());
    if let Some(most) = send_up_to {
        rtc.bwe().set_bitrate(Bitrate::ZERO, Bitrate::bps(most));
    }
    rtc
}

/// Tells the phone to begin with a good picture. By itself it starts at 300 kbit/s, which is a
/// blurry quarter-size picture for the first seconds, and that is made for the internet.
fn start_fast(sdp: &str) -> String {
    const HINT: &str = "x-google-start-bitrate=6000;x-google-min-bitrate=1500";
    let video: Vec<&str> = sdp
        .lines()
        .filter_map(|l| l.strip_prefix("a=rtpmap:"))
        .filter(|l| l.contains("H264/") || l.contains("VP8/"))
        .filter_map(|l| l.split(' ').next())
        .collect();
    let mut out = String::with_capacity(sdp.len() + 400);
    for line in sdp.lines() {
        let fmtp = line
            .strip_prefix("a=fmtp:")
            .and_then(|l| l.split(' ').next())
            .is_some_and(|pt| video.contains(&pt));
        out.push_str(line);
        if fmtp {
            out.push(';');
            out.push_str(HINT);
        }
        out.push_str("\r\n");
        // VP8 has no settings line of its own.
        if let Some(pt) = line
            .strip_prefix("a=rtpmap:")
            .filter(|l| l.contains("VP8/"))
            .and_then(|l| l.split(' ').next())
        {
            out.push_str(&format!("a=fmtp:{pt} {HINT}\r\n"));
        }
    }
    out
}

struct Packet {
    proto: Protocol,
    from: SocketAddr,
    to: SocketAddr,
    data: Vec<u8>,
}

type TcpWriters = Arc<std::sync::Mutex<HashMap<SocketAddr, mpsc::Sender<Vec<u8>>>>>;

struct Net {
    udp: Vec<(SocketAddr, Arc<UdpSocket>)>,
    tcp: TcpWriters,
    rx: mpsc::Receiver<Packet>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for Net {
    fn drop(&mut self) {
        for t in &self.tasks {
            t.abort();
        }
    }
}

/// Addresses other devices can reach us at. The usual home networks come first.
fn own_addresses(loopback: bool) -> Vec<IpAddr> {
    let mut list: Vec<IpAddr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .map(|i| i.ip())
        .filter(|ip| match ip {
            IpAddr::V4(v4) => !v4.is_link_local() || is_cable_range(*v4),
            IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) != 0xfe80,
        })
        .collect();
    list.sort_by_key(|ip| match ip {
        IpAddr::V4(v4) if v4.is_private() => 0,
        IpAddr::V4(_) => 1,
        IpAddr::V6(_) => 2,
    });
    list.dedup();
    list.truncate(12);
    if loopback || list.is_empty() {
        list.push(IpAddr::V4(Ipv4Addr::LOCALHOST));
    }
    list
}

/// Two devices on a plain cable give themselves 169.254 addresses.
fn is_cable_range(ip: Ipv4Addr) -> bool {
    ip.octets()[0] == 169
}

fn open_udp(ip: IpAddr) -> std::io::Result<UdpSocket> {
    let domain = if ip.is_ipv4() {
        socket2::Domain::IPV4
    } else {
        socket2::Domain::IPV6
    };
    let s = socket2::Socket::new(domain, socket2::Type::DGRAM, Some(socket2::Protocol::UDP))?;
    let _ = s.set_recv_buffer_size(SOCKET_BUFFER);
    let _ = s.set_send_buffer_size(SOCKET_BUFFER);
    s.set_nonblocking(true)?;
    s.bind(&SocketAddr::new(ip, 0).into())?;
    UdpSocket::from_std(s.into())
}

impl Net {
    async fn open(rtc: &mut Rtc, opts: &PeerOptions) -> Result<Self, MediaError> {
        let (tx, rx) = mpsc::channel::<Packet>(4_096);
        let mut net = Self {
            udp: Vec::new(),
            tcp: TcpWriters::default(),
            rx,
            tasks: Vec::new(),
        };
        for ip in own_addresses(opts.loopback) {
            let Ok(sock) = open_udp(ip) else { continue };
            let Ok(addr) = sock.local_addr() else {
                continue;
            };
            let Ok(c) = Candidate::host(addr, Protocol::Udp) else {
                continue;
            };
            rtc.add_local_candidate(c);
            let sock = Arc::new(sock);
            net.udp.push((addr, Arc::clone(&sock)));
            net.tasks
                .push(tokio::spawn(read_udp(sock, addr, tx.clone())));
        }
        if let Some(hook) = &opts.cable {
            if let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await {
                if let Ok(addr) = listener.local_addr() {
                    let made = Candidate::builder()
                        .tcp()
                        .host(addr)
                        .tcptype(TcpType::Passive)
                        .build();
                    if let (Ok(c), true) = (made, hook(addr.port())) {
                        rtc.add_local_candidate(c);
                        net.tasks.push(tokio::spawn(accept_tcp(
                            listener,
                            addr,
                            tx,
                            Arc::clone(&net.tcp),
                        )));
                    }
                }
            }
        }
        if net.udp.is_empty() && net.tasks.is_empty() {
            return Err(MediaError::Io("this computer has no network".to_owned()));
        }
        Ok(net)
    }

    async fn send(&self, proto: Protocol, from: SocketAddr, to: SocketAddr, data: &[u8]) {
        if proto == Protocol::Udp {
            if let Some((_, sock)) = self.udp.iter().find(|(a, _)| *a == from) {
                // Never wait long for one packet: this loop also reads. What is lost is asked for again.
                match tokio::time::timeout(MOST_SEND_WAIT, sock.send_to(data, to)).await {
                    Err(_) => eprintln!("DBW send gave up, {} bytes from {from} to {to}", data.len()),
                    Ok(Err(e)) => eprintln!("DBW send failed {e}, {} bytes from {from} to {to}", data.len()),
                    Ok(Ok(_)) => {}
                }
            }
            return;
        }
        let writer = {
            let map = self.tcp.lock().unwrap_or_else(|e| e.into_inner());
            map.get(&to).cloned()
        };
        if let Some(w) = writer {
            let _ = w.try_send(data.to_vec());
        }
    }
}

async fn read_udp(sock: Arc<UdpSocket>, addr: SocketAddr, tx: mpsc::Sender<Packet>) {
    let mut buf = vec![0u8; 2_048];
    loop {
        match sock.recv_from(&mut buf).await {
            Ok((n, from)) => {
                let p = Packet {
                    proto: Protocol::Udp,
                    from,
                    to: addr,
                    data: buf[..n].to_vec(),
                };
                if tx.send(p).await.is_err() {
                    return;
                }
            }
            // Windows reports an unreachable receiver here. The socket itself is fine.
            Err(_) => tokio::time::sleep(Duration::from_millis(5)).await,
        }
    }
}

async fn accept_tcp(
    listener: TcpListener,
    addr: SocketAddr,
    tx: mpsc::Sender<Packet>,
    writers: TcpWriters,
) {
    while let Ok((sock, from)) = listener.accept().await {
        let _ = sock.set_nodelay(true);
        let (w_tx, w_rx) = mpsc::channel(1_024);
        writers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(from, w_tx);
        let tx = tx.clone();
        let writers = Arc::clone(&writers);
        tokio::spawn(async move {
            run_tcp(sock, from, addr, tx, w_rx).await;
            writers
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&from);
        });
    }
}

/// Packets over TCP have their length in front (RFC 4571).
async fn run_tcp(
    sock: TcpStream,
    from: SocketAddr,
    addr: SocketAddr,
    tx: mpsc::Sender<Packet>,
    mut w_rx: mpsc::Receiver<Vec<u8>>,
) {
    let (mut r, mut w) = sock.into_split();
    let writing = async move {
        while let Some(data) = w_rx.recv().await {
            let mut framed = Vec::with_capacity(data.len() + 2);
            framed.extend_from_slice(&(data.len() as u16).to_be_bytes());
            framed.extend_from_slice(&data);
            if w.write_all(&framed).await.is_err() {
                return;
            }
        }
    };
    let reading = async move {
        let mut len = [0u8; 2];
        while r.read_exact(&mut len).await.is_ok() {
            let mut data = vec![0u8; u16::from_be_bytes(len) as usize];
            if r.read_exact(&mut data).await.is_err() {
                return;
            }
            let p = Packet {
                proto: Protocol::Tcp,
                from,
                to: addr,
                data,
            };
            if tx.send(p).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = writing => {}
        () = reading => {}
    }
}

#[derive(Default)]
struct Lines {
    video: Option<Mid>,
    sound: Option<Mid>,
}

struct Task {
    stream: String,
    of: String,
    rtc: Rtc,
    net: Net,
    out: mpsc::Sender<Message>,
    events: mpsc::Sender<PeerEvent>,
    pending: Option<SdpPendingOffer>,
    lines: Lines,
    channel: Option<ChannelId>,
    /// Candidates that came before the answer.
    early: Vec<String>,
    /// The way to the other side is open.
    open: bool,
    /// The first words of the encryption, when they came before the way was open. The other side would
    /// say them again only after a second.
    hello: Vec<Packet>,
    dbg: Arc<[AtomicU32; 8]>,
}

impl Task {
    async fn run(mut self, mut cmd_rx: mpsc::UnboundedReceiver<Cmd>) {
        if self.stream == "watch" {
            let d = Arc::downgrade(&self.dbg);
            let who = if self.pending.is_some() { "PHONE" } else { "PC" };
            std::thread::spawn(move || while let Some(d) = d.upgrade() {
                let n: Vec<u32> = d.iter().map(|a| a.load(Ordering::Relaxed)).collect();
                eprintln!("DBT watch {who} {:p} stage {} loops {} packets {} cmds {} timeouts {} sent {} events {}", Arc::as_ptr(&d), n[0], n[1], n[2], n[3], n[4], n[5], n[6]);
                drop(d);
                std::thread::sleep(Duration::from_secs(2));
            });
        }
        loop {
            self.dbg[0].store(1, Ordering::Relaxed);
            self.dbg[1].fetch_add(1, Ordering::Relaxed);
            let Some(deadline) = self.drain().await else {
                break;
            };
            let wait = tokio::time::Instant::from_std(deadline);
            self.dbg[0].store(2, Ordering::Relaxed);
            tokio::select! {
                got = self.net.rx.recv() => {
                    let Some(p) = got else { break };
                    self.dbg[2].fetch_add(1, Ordering::Relaxed);
                    self.take_packet(p);
                }
                got = cmd_rx.recv() => {
                    let Some(cmd) = got else { break };
                    self.dbg[0].store(3, Ordering::Relaxed);
                    self.dbg[3].fetch_add(1, Ordering::Relaxed);
                    if !self.take_cmd(cmd).await {
                        break;
                    }
                }
                () = tokio::time::sleep_until(wait) => {
                    self.dbg[4].fetch_add(1, Ordering::Relaxed);
                    if self.rtc.handle_input(Input::Timeout(Instant::now())).is_err() {
                        break;
                    }
                }
            }
        }
        // Say goodbye, so that the other side does not wait for a time-out.
        let _ = self.rtc.close();
        let _ = self.drain().await;
        let _ = self.events.send(PeerEvent::Closed).await;
    }

    /// Sends and reports everything that is ready. `None` when the connection is over.
    async fn drain(&mut self) -> Option<Instant> {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(t)) => {
                    if self.open && !self.hello.is_empty() {
                        for p in std::mem::take(&mut self.hello) {
                            self.take_packet(p);
                        }
                        continue;
                    }
                    return self.rtc.is_alive().then_some(t);
                }
                Ok(Output::Transmit(t)) => {
                    self.dbg[0].store(4, Ordering::Relaxed);
                    self.dbg[5].fetch_add(1, Ordering::Relaxed);
                    self.net
                        .send(t.proto, t.source, t.destination, &t.contents)
                        .await;
                }
                Ok(Output::Event(e)) => {
                    if let Event::IceConnectionStateChange(i) = &e {
                        self.open |= i.is_connected();
                    }
                    self.dbg[0].store(5, Ordering::Relaxed);
                    self.dbg[6].fetch_add(1, Ordering::Relaxed);
                    if self.stream == "watch" && matches!(e, Event::IceConnectionStateChange(_)) { eprintln!("DBT ice {e:?} {:p}", Arc::as_ptr(&self.dbg)); }
                    self.on_event(e).await;
                }
                Err(e) => {
                    log::warn!("rtc {}: {e}", self.stream);
                    return None;
                }
            }
        }
    }

    fn take_packet(&mut self, p: Packet) {
        let Ok(contents) = p.data.as_slice().try_into() else {
            return;
        };
        let input = Input::Receive(
            Instant::now(),
            Receive {
                proto: p.proto,
                source: p.from,
                destination: p.to,
                contents,
            },
        );
        if self.rtc.accepts(&input) {
            if let Err(e) = self.rtc.handle_input(input) {
                log::debug!("rtc {}: packet refused: {e}", self.stream);
            }
        } else if !self.open && self.hello.len() < 8 && matches!(p.data.first(), Some(20..=63)) {
            self.hello.push(p);
        }
    }

    async fn take_cmd(&mut self, cmd: Cmd) -> bool {
        match cmd {
            Cmd::Remote(Message::RtcAnswer { sdp, .. }) => {
                let Some(pending) = self.pending.take() else {
                    return true;
                };
                let done = SdpAnswer::from_sdp_string(&sdp)
                    .map_err(|e| e.to_string())
                    .and_then(|a| {
                        self.rtc
                            .sdp_api()
                            .accept_answer(pending, a)
                            .map_err(|e| e.to_string())
                    });
                if let Err(e) = done {
                    log::warn!("rtc {}: answer refused: {e}", self.stream);
                    return false;
                }
                for c in std::mem::take(&mut self.early) {
                    if self.drain().await.is_none() {
                        return false;
                    }
                    self.add_candidate(&c);
                }
            }
            Cmd::Remote(Message::RtcIce { c, .. }) => {
                if self.pending.is_some() {
                    self.early.push(c);
                } else {
                    self.add_candidate(&c);
                }
            }
            Cmd::Remote(Message::RtcClose { .. }) => return false,
            Cmd::Remote(_) => {}
            Cmd::Video { data, at, taken } => {
                if let Some(mid) = self.lines.video {
                    let ticks = (at.as_micros() as u64) * 9 / 100;
                    self.write(mid, &data, MediaTime::from_90khz(ticks), taken, |c| {
                        c == Codec::H264
                    });
                }
            }
            Cmd::Sound { data, rtp } => {
                if let Some(mid) = self.lines.sound {
                    let time = MediaTime::new(rtp, str0m::media::Frequency::FORTY_EIGHT_KHZ);
                    self.write(mid, &data, time, Instant::now(), |c| c == Codec::Opus);
                }
            }
            Cmd::Data(data) => {
                if let Some(mut ch) = self.channel.and_then(|id| self.rtc.channel(id)) {
                    let _ = ch.write(true, &data);
                }
            }
            Cmd::AskKey => {
                if let Some(mid) = self.lines.video {
                    if let Some(mut w) = self.rtc.writer(mid) {
                        let _ = w.request_keyframe(None, KeyframeRequestKind::Pli);
                    }
                }
            }
            Cmd::Close => {
                let _ = self
                    .out
                    .send(Message::RtcClose {
                        s: self.stream.clone(),
                        of: Some(self.of.clone()),
                    })
                    .await;
                return false;
            }
        }
        true
    }

    fn add_candidate(&mut self, line: &str) {
        let line = line.trim().trim_start_matches("a=");
        if line.is_empty() {
            return;
        }
        match Candidate::from_sdp_string(line) {
            Ok(c) => self.rtc.add_remote_candidate(c),
            Err(e) => log::debug!("rtc {}: candidate skipped: {e}", self.stream),
        }
    }

    fn write(
        &mut self,
        mid: Mid,
        data: &[u8],
        time: MediaTime,
        taken: Instant,
        wanted: impl Fn(Codec) -> bool,
    ) {
        let Some(writer) = self.rtc.writer(mid) else {
            return;
        };
        let pt = writer
            .payload_params()
            .find(|p| wanted(p.spec().codec))
            .map(str0m::format::PayloadParams::pt);
        if let Some(pt) = pt {
            if let Err(e) = writer.write(pt, taken, time, data) {
                log::debug!("rtc {}: not sent: {e}", self.stream);
            }
        }
    }

    async fn on_event(&mut self, e: Event) {
        let out = match e {
            Event::Connected => PeerEvent::Connected,
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                PeerEvent::Interrupted
            }
            Event::IceConnectionStateChange(IceConnectionState::Completed) => PeerEvent::Connected,
            Event::MediaAdded(m) => {
                match m.kind {
                    MediaKind::Video => self.lines.video = Some(m.mid),
                    MediaKind::Audio => self.lines.sound = Some(m.mid),
                }
                return;
            }
            Event::MediaData(d) => match d.params.spec().codec {
                Codec::Opus => PeerEvent::Sound(EncodedSound {
                    rtp: d.time.numer(),
                    stereo: true,
                    data: d.data,
                }),
                codec => {
                    let codec = match codec {
                        Codec::H264 => VideoCodec::H264,
                        Codec::Vp8 => VideoCodec::Vp8,
                        _ => return,
                    };
                    PeerEvent::Video(EncodedVideo {
                        codec,
                        key: d.is_keyframe(),
                        contiguous: d.contiguous,
                        rotation: turn_of(d.ext_vals.video_orientation),
                        arrived: d.network_time,
                        data: d.data,
                    })
                }
            },
            Event::ChannelOpen(id, _) => {
                self.channel = Some(id);
                PeerEvent::DataOpen
            }
            Event::ChannelData(d) => PeerEvent::Data(d.data),
            Event::KeyframeRequest(_) => PeerEvent::WantsKey,
            Event::EgressBitrateEstimate(BweKind::Twcc {
                estimate: bitrate, ..
            }) => PeerEvent::Room(bitrate.as_u64()),
            _ => return,
        };
        // Pictures and sound must not wait: a full queue means the reader is behind.
        if let Err(mpsc::error::TrySendError::Full(e)) = self.events.try_send(out) {
            if !matches!(e, PeerEvent::Video(_) | PeerEvent::Sound(_)) {
                let _ = self.events.send(e).await;
            }
        }
    }
}

/// The clockwise turn the picture needs. On the wire 1 means 90 degrees; the library names that
/// value after the camera's own angle, which is the other way round.
fn turn_of(o: Option<str0m::rtp::VideoOrientation>) -> u16 {
    use str0m::rtp::VideoOrientation as V;
    match o {
        Some(V::Deg270) => 90,
        Some(V::Deg180) => 180,
        Some(V::Deg90) => 270,
        _ => 0,
    }
}

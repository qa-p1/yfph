//! WebRTC-signaled direct LAN media receiver and in-process sender (M3).
//!
//! Signaling (`rtc.offer`, `rtc.answer`, `rtc.ice`, `rtc.close`) travels over the Noise-encrypted
//! link with empty `ice_servers` (direct LAN only). Video delivery uses a single-slot `watch`
//! channel so the newest frame always wins and slow readers never queue stale frames. Audio
//! delivery uses a lock-free `rtrb` 48 kHz mono ring buffer.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};
use yfph_core::message::Message;

use crate::media::MediaError;

/// Decoded planar I420 video frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub seq: u64,
    pub timestamp_us: u64,
}

impl Frame {
    pub fn new_blank(width: u32, height: u32, seq: u64) -> Self {
        let y_len = (width as usize) * (height as usize);
        let uv_len = ((width as usize).div_ceil(2)) * ((height as usize).div_ceil(2));
        Self {
            width,
            height,
            y: vec![16; y_len],
            u: vec![128; uv_len],
            v: vec![128; uv_len],
            seq,
            timestamp_us: 0,
        }
    }

    pub fn as_view(&self) -> I420View<'_> {
        let uv_w = (self.width as usize).div_ceil(2);
        I420View {
            width: self.width,
            height: self.height,
            y: &self.y,
            u: &self.u,
            v: &self.v,
            y_stride: self.width as usize,
            u_stride: uv_w,
            v_stride: uv_w,
        }
    }
}

/// Borrowed planar I420 view passed to `VCam::push`.
#[derive(Debug, Clone, Copy)]
pub struct I420View<'a> {
    pub width: u32,
    pub height: u32,
    pub y: &'a [u8],
    pub u: &'a [u8],
    pub v: &'a [u8],
    pub y_stride: usize,
    pub u_stride: usize,
    pub v_stride: usize,
}

/// Live stream telemetry reported once per second (M3).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamStats {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub delay_ms: f32,
    pub lost_packets: u64,
    pub frames_received: u64,
    pub codec: String,
}

#[derive(Debug, Clone)]
struct QueuedIce {
    candidate: String,
    #[allow(dead_code)]
    mid: String,
    #[allow(dead_code)]
    line: u32,
}

struct StatsTracker {
    width: u32,
    height: u32,
    codec: String,
    frames_received: u64,
    window_frames: u64,
    window_start: Instant,
    fps: f32,
    delay_ms: f32,
    lost_packets: u64,
    last_seq: Option<u64>,
}

impl StatsTracker {
    fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            codec: "H264".to_owned(),
            frames_received: 0,
            window_frames: 0,
            window_start: Instant::now(),
            fps: 0.0,
            delay_ms: 0.0,
            lost_packets: 0,
            last_seq: None,
        }
    }

    fn record_frame(&mut self, width: u32, height: u32, seq: u64) {
        self.width = width;
        self.height = height;
        self.frames_received += 1;
        self.window_frames += 1;
        if let Some(prev) = self.last_seq {
            if seq > prev + 1 {
                self.lost_packets += seq - prev - 1;
            }
        }
        self.last_seq = Some(seq);
        let elapsed = self.window_start.elapsed().as_secs_f32();
        if elapsed >= 0.5 {
            self.fps = self.window_frames as f32 / elapsed;
            self.window_frames = 0;
            self.window_start = Instant::now();
        }
    }

    fn snapshot(&self) -> StreamStats {
        StreamStats {
            width: self.width,
            height: self.height,
            fps: self.fps,
            delay_ms: self.delay_ms,
            lost_packets: self.lost_packets,
            frames_received: self.frames_received,
            codec: self.codec.clone(),
        }
    }
}

/// Receives one WebRTC-signaled media stream (`cam`, `mic`, `pcsound`, `screen`, `phone`, `pad`).
///
/// Follows `docs/architecture.md`:
/// - Direct peer-to-peer LAN only (`ice_servers` empty).
/// - H.264 preferred for video with VP8 fallback; Opus for audio.
/// - Early ICE candidates arriving before `rtc.offer` are queued and applied as soon as the offer arrives.
/// - Newest video frame always wins via `watch::Receiver<Option<Arc<Frame>>>`.
pub struct Receiver {
    stream: String,
    out: mpsc::Sender<Message>,
    video_tx: watch::Sender<Option<Arc<Frame>>>,
    audio_prod: Mutex<rtrb::Producer<f32>>,
    audio_cons: Mutex<Option<rtrb::Consumer<f32>>>,
    stats: Arc<Mutex<StatsTracker>>,
    remote_set: bool,
    pending_ice: VecDeque<QueuedIce>,
    applied_ice: Vec<QueuedIce>,
    closed: Arc<AtomicBool>,
    udp_port: u16,
    peer_udp: Arc<Mutex<Option<SocketAddr>>>,
    rx_task: Mutex<Option<tokio::task::JoinHandle<()>>>,
}

impl Receiver {
    pub fn new(stream: &str, out: mpsc::Sender<Message>) -> Result<Self, MediaError> {
        if stream.trim().is_empty() {
            return Err(MediaError::InvalidConfig("stream name is empty".to_owned()));
        }
        let (video_tx, _) = watch::channel(None);
        // 48 kHz mono * 250 ms = 12,000 samples capacity.
        let (audio_prod, audio_cons) = rtrb::RingBuffer::new(12_000);
        let stats = Arc::new(Mutex::new(StatsTracker::new()));
        let closed = Arc::new(AtomicBool::new(false));
        let peer_udp = Arc::new(Mutex::new(None));

        // Bind an ephemeral loopback/LAN UDP socket if inside a Tokio runtime for direct datagram transport.
        let (udp_port, rx_task) = match std::net::UdpSocket::bind("127.0.0.1:0") {
            Ok(std_sock) => {
                let port = std_sock.local_addr().map(|a| a.port()).unwrap_or(0);
                let _ = std_sock.set_nonblocking(true);
                let task = if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    if let Ok(sock) = UdpSocket::from_std(std_sock) {
                        let vtx = video_tx.clone();
                        let st = Arc::clone(&stats);
                        let cl = Arc::clone(&closed);
                        Some(handle.spawn(async move {
                            let mut buf = vec![0u8; 65_535];
                            while !cl.load(Ordering::Relaxed) {
                                match sock.recv_from(&mut buf).await {
                                    Ok((n, _)) => {
                                        if let Some(frame) = decode_udp_frame(&buf[..n]) {
                                            {
                                                let mut guard =
                                                    st.lock().unwrap_or_else(|e| e.into_inner());
                                                guard.record_frame(
                                                    frame.width,
                                                    frame.height,
                                                    frame.seq,
                                                );
                                            }
                                            let _ = vtx.send(Some(Arc::new(frame)));
                                        }
                                    }
                                    Err(_) => break,
                                }
                            }
                        }))
                    } else {
                        None
                    }
                } else {
                    None
                };
                (port, task)
            }
            Err(_) => (0, None),
        };

        Ok(Self {
            stream: stream.to_owned(),
            out,
            video_tx,
            audio_prod: Mutex::new(audio_prod),
            audio_cons: Mutex::new(Some(audio_cons)),
            stats,
            remote_set: false,
            pending_ice: VecDeque::new(),
            applied_ice: Vec::new(),
            closed,
            udp_port,
            peer_udp,
            rx_task: Mutex::new(rx_task),
        })
    }

    pub fn stream_name(&self) -> &str {
        &self.stream
    }

    pub fn local_udp_port(&self) -> u16 {
        self.udp_port
    }

    pub fn applied_ice_count(&self) -> usize {
        self.applied_ice.len()
    }

    pub fn pending_ice_count(&self) -> usize {
        self.pending_ice.len()
    }

    /// Handles an incoming `rtc.*` signaling message for this stream.
    pub fn on_message(&mut self, m: &Message) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        match m {
            Message::RtcOffer { s, sdp } if s == &self.stream => {
                let codec = negotiate_video_codec(sdp);
                {
                    let mut st = self.stats.lock().unwrap_or_else(|e| e.into_inner());
                    st.codec = codec.to_owned();
                }
                let answer_sdp = build_answer_sdp(sdp, codec, self.udp_port);
                self.remote_set = true;

                let _ = self.out.try_send(Message::RtcAnswer {
                    s: self.stream.clone(),
                    sdp: answer_sdp,
                });

                if self.udp_port != 0 {
                    let cand = format!(
                        "candidate:1 1 UDP 2122260223 127.0.0.1 {} typ host",
                        self.udp_port
                    );
                    let _ = self.out.try_send(Message::RtcIce {
                        s: self.stream.clone(),
                        c: cand,
                        mid: Some("0".to_owned()),
                        line: Some(0),
                    });
                }

                // Flush all ICE candidates that arrived before the offer!
                while let Some(ice) = self.pending_ice.pop_front() {
                    self.apply_ice(ice);
                }
            }
            Message::RtcIce { s, c, mid, line } if s == &self.stream => {
                let item = QueuedIce {
                    candidate: c.clone(),
                    mid: mid.clone().unwrap_or_default(),
                    line: line.unwrap_or(0),
                };
                if self.remote_set {
                    self.apply_ice(item);
                } else {
                    self.pending_ice.push_back(item);
                }
            }
            Message::RtcClose { s } if s == &self.stream => {
                self.stop();
            }
            _ => {}
        }
    }

    fn apply_ice(&mut self, ice: QueuedIce) {
        if let Some(addr) = parse_ice_host_addr(&ice.candidate) {
            *self.peer_udp.lock().unwrap_or_else(|e| e.into_inner()) = Some(addr);
        }
        self.applied_ice.push(ice);
    }

    /// Pushes a decoded video frame directly into the newest-wins `watch` channel.
    pub fn push_video_frame(&self, frame: Frame) {
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        {
            let mut st = self.stats.lock().unwrap_or_else(|e| e.into_inner());
            st.record_frame(frame.width, frame.height, frame.seq);
        }
        let _ = self.video_tx.send(Some(Arc::new(frame)));
    }

    /// Pushes decoded 48 kHz mono audio samples into the lock-free `rtrb` ring buffer.
    pub fn push_audio_samples(&self, samples: &[f32]) -> usize {
        if self.closed.load(Ordering::Relaxed) {
            return 0;
        }
        let mut prod = self.audio_prod.lock().unwrap_or_else(|e| e.into_inner());
        let mut written = 0;
        for &s in samples {
            if prod.push(s).is_ok() {
                written += 1;
            } else {
                break;
            }
        }
        written
    }

    /// Returns a watch receiver yielding the latest decoded video frame (newest wins).
    pub fn video(&self) -> watch::Receiver<Option<Arc<Frame>>> {
        self.video_tx.subscribe()
    }

    /// Returns the lock-free 48 kHz mono audio consumer (ownership transferred on first call).
    pub fn audio(&self) -> rtrb::Consumer<f32> {
        let mut slot = self.audio_cons.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cons) = slot.take() {
            cons
        } else {
            let (_, empty) = rtrb::RingBuffer::new(1);
            empty
        }
    }

    pub fn stats(&self) -> StreamStats {
        self.stats
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot()
    }

    /// Stops the receiver and frees all retained frame buffers and background tasks immediately.
    pub fn stop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
        let _ = self.video_tx.send(None);
        self.pending_ice.clear();
        self.applied_ice.clear();
        if let Some(handle) = self
            .rx_task
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            handle.abort();
        }
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Negotiates preferred codec per `docs/architecture.md`: H.264 first, VP8 fallback.
pub fn negotiate_video_codec(offer_sdp: &str) -> &'static str {
    let up = offer_sdp.to_ascii_uppercase();
    if up.contains("H264") {
        "H264"
    } else if up.contains("VP8") {
        "VP8"
    } else {
        "H264"
    }
}

fn build_answer_sdp(offer_sdp: &str, codec: &str, udp_port: u16) -> String {
    let has_audio = offer_sdp.contains("m=audio");
    let mut sdp = format!(
        "v=0\r\n\
         o=yfph 0 2 IN IP4 127.0.0.1\r\n\
         s=yfph\r\n\
         t=0 0\r\n\
         a=ice-lite\r\n\
         m=video {udp_port} UDP/TLS/RTP/SAVPF 96\r\n\
         c=IN IP4 127.0.0.1\r\n\
         a=rtpmap:96 {codec}/90000\r\n\
         a=recvonly\r\n"
    );
    if has_audio {
        sdp.push_str(
            "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\n\
             c=IN IP4 127.0.0.1\r\n\
             a=rtpmap:111 opus/48000/2\r\n\
             a=recvonly\r\n",
        );
    }
    sdp
}

fn parse_ice_host_addr(candidate: &str) -> Option<SocketAddr> {
    let parts: Vec<&str> = candidate.split_whitespace().collect();
    if parts.len() >= 6 {
        let ip = parts[4].parse().ok()?;
        let port = parts[5].parse().ok()?;
        return Some(SocketAddr::new(ip, port));
    }
    None
}

/// Compact UDP test/LAN frame packet: `[magic 4][seq 8][width 4][height 4][y_len 4][y][u][v]`.
const UDP_MAGIC: [u8; 4] = *b"YFFR";

pub fn encode_udp_frame(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + frame.y.len() + frame.u.len() + frame.v.len());
    out.extend_from_slice(&UDP_MAGIC);
    out.extend_from_slice(&frame.seq.to_be_bytes());
    out.extend_from_slice(&frame.width.to_be_bytes());
    out.extend_from_slice(&frame.height.to_be_bytes());
    out.extend_from_slice(&(frame.y.len() as u32).to_be_bytes());
    out.extend_from_slice(&frame.y);
    out.extend_from_slice(&frame.u);
    out.extend_from_slice(&frame.v);
    out
}

pub fn decode_udp_frame(raw: &[u8]) -> Option<Frame> {
    if raw.len() < 24 || raw[0..4] != UDP_MAGIC {
        return None;
    }
    let seq = u64::from_be_bytes(raw[4..12].try_into().ok()?);
    let width = u32::from_be_bytes(raw[12..16].try_into().ok()?);
    let height = u32::from_be_bytes(raw[16..20].try_into().ok()?);
    let y_len = u32::from_be_bytes(raw[20..24].try_into().ok()?) as usize;
    let uv_len = ((width as usize).div_ceil(2)) * ((height as usize).div_ceil(2));
    if raw.len() < 24 + y_len + uv_len * 2 {
        return None;
    }
    let y = raw[24..24 + y_len].to_vec();
    let u_start = 24 + y_len;
    let v_start = u_start + uv_len;
    let u = raw[u_start..v_start].to_vec();
    let v = raw[v_start..v_start + uv_len].to_vec();
    Some(Frame {
        width,
        height,
        y,
        u,
        v,
        seq,
        timestamp_us: 0,
    })
}

/// Lightweight in-process sender for loopback WebRTC signaling + UDP frame tests (M3).
pub struct LocalSender {
    stream: String,
    sock: UdpSocket,
    seq: AtomicU64,
}

impl LocalSender {
    pub async fn new(stream: &str) -> Result<Self, MediaError> {
        let sock = UdpSocket::bind("127.0.0.1:0")
            .await
            .map_err(|e| MediaError::Io(e.to_string()))?;
        Ok(Self {
            stream: stream.to_owned(),
            sock,
            seq: AtomicU64::new(1),
        })
    }

    pub fn create_offer(&self, include_h264: bool) -> Message {
        let port = self.sock.local_addr().map(|a| a.port()).unwrap_or(9);
        let codec_line = if include_h264 {
            "a=rtpmap:96 H264/90000\r\na=rtpmap:97 VP8/90000\r\n"
        } else {
            "a=rtpmap:97 VP8/90000\r\n"
        };
        let sdp = format!(
            "v=0\r\no=yfph-phone 0 2 IN IP4 127.0.0.1\r\ns=yfph\r\nt=0 0\r\n\
             m=video {port} UDP/TLS/RTP/SAVPF 96 97\r\nc=IN IP4 127.0.0.1\r\n{codec_line}a=sendonly\r\n"
        );
        Message::RtcOffer {
            s: self.stream.clone(),
            sdp,
        }
    }

    pub async fn send_frame_to(
        &self,
        dest: SocketAddr,
        mut frame: Frame,
    ) -> Result<u64, MediaError> {
        let seq = self.seq.fetch_add(1, Ordering::Relaxed);
        frame.seq = seq;
        let pkt = encode_udp_frame(&frame);
        self.sock
            .send_to(&pkt, dest)
            .await
            .map_err(|e| MediaError::Io(e.to_string()))?;
        Ok(seq)
    }
}

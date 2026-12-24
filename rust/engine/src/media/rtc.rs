//! Live streams to and from a phone: `cam`, `mic`, `pad`, `phone` come in; `pcsound`, `screen` go
//! out. Built on [`Peer`], with decoding and encoding on their own threads.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{mpsc, watch};
use yfph_core::message::Message;

use crate::media::codec::{
    SoundDecoder, SoundEncoder, VideoContent, VideoDecoder, VideoEncoder, SOUND_BLOCK,
};
use crate::media::peer::{EncodedVideo, Peer, PeerEvent, PeerOptions, Sends};
use crate::media::MediaError;

pub use crate::media::frame::{Frame, I420View, Shot};

/// What a stream is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamState {
    Connecting,
    Live,
    /// Nothing arrives at the moment.
    Interrupted,
    Closed,
}

/// Numbers about a stream, fresh once a second.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamStats {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    /// From arrival of a picture's first packet to the decoded picture.
    pub delay_ms: f32,
    /// Pictures that could not be shown because something was lost.
    pub lost: u64,
    pub frames: u64,
    pub codec: String,
}

struct Counter {
    stats: StreamStats,
    since: Instant,
    in_window: u32,
}

impl Counter {
    fn new() -> Self {
        Self {
            stats: StreamStats::default(),
            since: Instant::now(),
            in_window: 0,
        }
    }

    fn picture(&mut self, f: &Frame, codec: &str, delay: Duration) {
        let s = &mut self.stats;
        s.width = f.width;
        s.height = f.height;
        s.frames += 1;
        if s.codec != codec {
            codec.clone_into(&mut s.codec);
        }
        let ms = delay.as_secs_f32() * 1_000.0;
        s.delay_ms = if s.frames == 1 {
            ms
        } else {
            s.delay_ms * 0.9 + ms * 0.1
        };
        self.in_window += 1;
        let secs = self.since.elapsed().as_secs_f32();
        if secs >= 1.0 {
            s.fps = self.in_window as f32 / secs;
            self.in_window = 0;
            self.since = Instant::now();
        }
    }
}

type SoundFn = Box<dyn FnMut(&[f32]) + Send>;
type DataFn = Box<dyn FnMut(&[u8]) + Send>;
type StateFn = Box<dyn FnMut(StreamState) + Send>;

/// Who gets what arrives. Each is called in order, one call at a time.
#[derive(Default)]
pub struct Handlers {
    /// Samples at 48 kHz, one channel, or two interleaved with `stereo`.
    pub sound: Option<SoundFn>,
    pub stereo: bool,
    pub data: Option<DataFn>,
    pub state: Option<StateFn>,
}

/// One stream from a phone.
pub struct Receiver {
    peer: Arc<Peer>,
    video: watch::Receiver<Option<Shot>>,
    counter: Arc<Mutex<Counter>>,
}

impl Receiver {
    pub async fn start(
        stream: &str,
        offer: &str,
        out: mpsc::Sender<Message>,
        opts: PeerOptions,
        handlers: Handlers,
    ) -> Result<Self, MediaError> {
        let (peer, events) = Peer::answer(stream, offer, out, opts).await?;
        let peer = Arc::new(peer);
        let (video_tx, video) = watch::channel(None);
        let counter = Arc::new(Mutex::new(Counter::new()));
        let decoder = DecodeThread::start(
            stream,
            Arc::downgrade(&peer),
            video_tx,
            Arc::clone(&counter),
        );
        tokio::spawn(receive(events, decoder, handlers));
        Ok(Self {
            peer,
            video,
            counter,
        })
    }

    pub fn on_message(&self, m: Message) {
        self.peer.on_message(m);
    }

    /// The newest picture. A slow reader skips pictures, they are never queued.
    pub fn video(&self) -> watch::Receiver<Option<Shot>> {
        self.video.clone()
    }

    /// Sends bytes back over the stream's data channel.
    pub fn send_data(&self, data: Vec<u8>) {
        self.peer.send_data(data);
    }

    pub fn peer(&self) -> Arc<Peer> {
        Arc::clone(&self.peer)
    }

    pub fn stats(&self) -> StreamStats {
        self.counter
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stats
            .clone()
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.peer.close();
    }
}

async fn receive(
    mut events: mpsc::Receiver<PeerEvent>,
    decoder: DecodeThread,
    mut handlers: Handlers,
) {
    let mut sound = SoundDecoder::new(if handlers.stereo { 2 } else { 1 }).ok();
    let mut pcm = Vec::with_capacity(SOUND_BLOCK * 12);
    let mut tell = move |s: StreamState| {
        if let Some(f) = handlers.state.as_mut() {
            f(s);
        }
    };
    tell(StreamState::Connecting);
    while let Some(e) = events.recv().await {
        match e {
            PeerEvent::Connected => tell(StreamState::Live),
            PeerEvent::Interrupted => tell(StreamState::Interrupted),
            PeerEvent::Video(v) => decoder.push(v),
            PeerEvent::Sound(s) => {
                let (Some(dec), Some(f)) = (sound.as_mut(), handlers.sound.as_mut()) else {
                    continue;
                };
                pcm.clear();
                if dec.decode(s.rtp, &s.data, &mut pcm).is_ok() && !pcm.is_empty() {
                    f(&pcm);
                }
            }
            PeerEvent::Data(d) => {
                if let Some(f) = handlers.data.as_mut() {
                    f(&d);
                }
            }
            PeerEvent::Closed => break,
            PeerEvent::DataOpen | PeerEvent::WantsKey | PeerEvent::Room(_) => {}
        }
    }
    tell(StreamState::Closed);
}

/// Behind by more than this, the decoder skips to the next full picture.
const MOST_WAITING: u32 = 12;

struct DecodeThread {
    tx: std::sync::mpsc::Sender<EncodedVideo>,
    waiting: Arc<AtomicU32>,
}

impl DecodeThread {
    fn start(
        stream: &str,
        peer: std::sync::Weak<Peer>,
        out: watch::Sender<Option<Shot>>,
        counter: Arc<Mutex<Counter>>,
    ) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<EncodedVideo>();
        let waiting = Arc::new(AtomicU32::new(0));
        let left = Arc::clone(&waiting);
        let name = format!("decode {stream}");
        let spawned = std::thread::Builder::new()
            .name(name)
            .spawn(move || decode_loop(&rx, &left, &peer, &out, &counter));
        if let Err(e) = spawned {
            log::warn!("no thread for decoding: {e}");
        }
        Self { tx, waiting }
    }

    fn push(&self, v: EncodedVideo) {
        self.waiting.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(v);
    }
}

fn decode_loop(
    rx: &std::sync::mpsc::Receiver<EncodedVideo>,
    waiting: &AtomicU32,
    peer: &std::sync::Weak<Peer>,
    out: &watch::Sender<Option<Shot>>,
    counter: &Mutex<Counter>,
) {
    let mut decoder: Option<VideoDecoder> = None;
    let mut need_key = true;
    let mut asked: Option<Instant> = None;
    let mut got = 0u32;
    while let Ok(v) = rx.recv() {
        let behind = waiting.fetch_sub(1, Ordering::Relaxed);
        got += 1;
        if got % 30 == 1 || (need_key && got < 400) { eprintln!("DBD {} {:?} got {got} key {} contiguous {} behind {behind} need {need_key} bytes {} late {}", std::thread::current().name().unwrap_or(""), std::thread::current().id(), v.key, v.contiguous, v.data.len(), v.arrived.elapsed().as_millis()); }
        if v.key {
            need_key = false;
        } else if !v.contiguous || behind > MOST_WAITING {
            need_key = true;
        }
        if need_key {
            counter.lock().unwrap_or_else(|e| e.into_inner()).stats.lost += 1;
            if asked.is_none_or(|t| t.elapsed() > Duration::from_millis(300)) {
                asked = Some(Instant::now());
                let Some(p) = peer.upgrade() else { return };
                p.ask_key();
            }
            continue;
        }
        if decoder.as_ref().is_none_or(|d| d.codec() != v.codec) {
            decoder = VideoDecoder::new(v.codec).ok();
        }
        let Some(dec) = decoder.as_mut() else {
            continue;
        };
        match dec.decode(&v.data) {
            Ok(Some(frame)) => {
                counter.lock().unwrap_or_else(|e| e.into_inner()).picture(
                    &frame,
                    v.codec.label(),
                    v.arrived.elapsed(),
                );
                let shot = Shot {
                    frame: Arc::new(frame),
                    rotation: v.rotation,
                    at: v.arrived,
                };
                if out.send(Some(shot)).is_err() {
                    return;
                }
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("DBD picture not decoded: {e}");
                need_key = true;
                decoder = None;
            }
        }
    }
}

/// Sound from the computer to a phone.
pub struct SoundSender {
    peer: Arc<Peer>,
    encoder: SoundEncoder,
    rtp: u64,
    rest: Vec<f32>,
}

impl SoundSender {
    pub fn new(peer: Arc<Peer>, bitrate: i32) -> Result<Self, MediaError> {
        Ok(Self {
            peer,
            encoder: SoundEncoder::new(bitrate)?,
            rtp: 0,
            rest: Vec::with_capacity(SOUND_BLOCK * 4),
        })
    }

    /// Any number of interleaved stereo samples at 48 kHz.
    pub fn push(&mut self, stereo: &[f32]) -> Result<(), MediaError> {
        self.rest.extend_from_slice(stereo);
        while self.rest.len() >= SOUND_BLOCK * 2 {
            let data = self.encoder.encode(&self.rest[..SOUND_BLOCK * 2])?;
            self.peer.send_sound(data, self.rtp);
            self.rtp += SOUND_BLOCK as u64;
            self.rest.drain(..SOUND_BLOCK * 2);
        }
        Ok(())
    }
}

/// Pictures from the computer to a phone. Encoding runs on its own thread; only the newest picture
/// waits.
pub struct VideoSender {
    peer: Arc<Peer>,
    tx: watch::Sender<Option<Arc<Frame>>>,
    stop: Arc<AtomicBool>,
}

impl VideoSender {
    fn start(peer: Arc<Peer>, shared: Arc<SendState>, content: VideoContent, fps: u32) -> Self {
        let (tx, rx) = watch::channel(None);
        let stop = Arc::new(AtomicBool::new(false));
        let (p, s) = (Arc::clone(&peer), Arc::clone(&stop));
        let handle = tokio::runtime::Handle::current();
        let spawned = std::thread::Builder::new()
            .name("encode".to_owned())
            .spawn(move || encode_loop(&p, &shared, &s, rx, content, fps, &handle));
        if let Err(e) = spawned {
            log::warn!("no thread for encoding: {e}");
        }
        Self { peer, tx, stop }
    }

    pub fn push(&self, f: Arc<Frame>) {
        let _ = self.tx.send(Some(f));
    }

    pub fn peer(&self) -> &Arc<Peer> {
        &self.peer
    }
}

impl Drop for VideoSender {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct SendState {
    wants_key: AtomicBool,
    live: AtomicBool,
    /// Kilobits a second the network has room for.
    room_kbps: AtomicU32,
    most_kbps: AtomicU32,
}

fn encode_loop(
    peer: &Peer,
    shared: &SendState,
    stop: &AtomicBool,
    mut rx: watch::Receiver<Option<Arc<Frame>>>,
    content: VideoContent,
    fps: u32,
    handle: &tokio::runtime::Handle,
) {
    let start = Instant::now();
    let mut encoder: Option<VideoEncoder> = None;
    let mut size = (0, 0);
    let mut waiting: Option<Arc<Frame>> = None;
    // A still picture is sent a few times more, each time sharper.
    let mut refine = 0u8;
    let (mut rounds, mut sent) = (0u32, 0u32);
    while !stop.load(Ordering::Relaxed) {
        let next = handle.block_on(async {
            tokio::time::timeout(Duration::from_millis(100), rx.changed()).await
        });
        match next {
            Ok(Ok(())) => {
                waiting = rx.borrow_and_update().clone();
                refine = 4;
            }
            Ok(Err(_)) => return,
            // A still screen sends nothing, but a phone that lost a picture needs one again.
            Err(_) => {
                if refine > 0 {
                    refine -= 1;
                } else if !shared.wants_key.load(Ordering::Relaxed) {
                    continue;
                }
            }
        }
        let Some(frame) = waiting.clone() else {
            continue;
        };
        if !shared.live.load(Ordering::Relaxed) {
            continue;
        }
        let kbps = shared
            .room_kbps
            .load(Ordering::Relaxed)
            .clamp(500, shared.most_kbps.load(Ordering::Relaxed).max(500));
        let bits = kbps * 1_000;
        if encoder.is_none() || size != (frame.width, frame.height) {
            encoder = VideoEncoder::new(content, bits, fps).ok();
            size = (frame.width, frame.height);
        }
        let Some(enc) = encoder.as_mut() else { return };
        let _ = enc.set_bitrate(bits);
        let key = shared.wants_key.swap(false, Ordering::Relaxed);
        rounds += 1;
        if key || rounds % 30 == 1 { eprintln!("DBE {} {:?} {}ms round {rounds} kbps {kbps} key {key} sent {sent}", peer.stream(), std::thread::current().id(), start.elapsed().as_millis()); }
        let taken = Instant::now();
        match enc.encode(&frame, key, start.elapsed()) {
            Ok(Some(p)) => { sent += 1; peer.send_video(p.data, start.elapsed(), taken) }
            Ok(None) => {}
            Err(e) => eprintln!("DBE picture not encoded: {e}"),
        }
    }
}

/// What to send on a new stream.
#[derive(Debug, Clone, Copy)]
pub struct SendPlan {
    pub video: Option<(VideoContent, u32)>,
    pub sound: bool,
    pub data: bool,
    pub most_bits: u64,
}

/// One stream to a phone.
pub struct Sender {
    pub peer: Arc<Peer>,
    pub video: Option<VideoSender>,
    shared: Arc<SendState>,
}

impl Sender {
    pub async fn start(
        stream: &str,
        plan: SendPlan,
        out: mpsc::Sender<Message>,
        opts: PeerOptions,
        mut handlers: Handlers,
    ) -> Result<Self, MediaError> {
        let sends = Sends {
            video: plan.video.is_some(),
            sound: plan.sound,
            data: plan.data,
            most: plan.most_bits,
        };
        let (peer, mut events) = Peer::offer(stream, sends, out, opts).await?;
        let peer = Arc::new(peer);
        let shared = Arc::new(SendState::default());
        shared.room_kbps.store(8_000, Ordering::Relaxed);
        shared
            .most_kbps
            .store((plan.most_bits / 1_000) as u32, Ordering::Relaxed);
        let video = plan.video.map(|(content, fps)| {
            VideoSender::start(Arc::clone(&peer), Arc::clone(&shared), content, fps)
        });
        let state = Arc::clone(&shared);
        tokio::spawn(async move {
            let mut tell = |s: StreamState| {
                if let Some(f) = handlers.state.as_mut() {
                    f(s);
                }
            };
            tell(StreamState::Connecting);
            while let Some(e) = events.recv().await {
                match e {
                    PeerEvent::Connected => {
                        if !state.live.swap(true, Ordering::Relaxed) {
                            state.wants_key.store(true, Ordering::Relaxed);
                        }
                        tell(StreamState::Live);
                    }
                    PeerEvent::Interrupted => tell(StreamState::Interrupted),
                    PeerEvent::WantsKey => state.wants_key.store(true, Ordering::Relaxed),
                    PeerEvent::Room(bits) => state
                        .room_kbps
                        .store((bits / 1_000) as u32, Ordering::Relaxed),
                    PeerEvent::Data(d) => {
                        if let Some(f) = handlers.data.as_mut() {
                            f(&d);
                        }
                    }
                    PeerEvent::Closed => break,
                    PeerEvent::DataOpen | PeerEvent::Video(_) | PeerEvent::Sound(_) => {}
                }
            }
            state.live.store(false, Ordering::Relaxed);
            tell(StreamState::Closed);
        });
        Ok(Self {
            peer,
            video,
            shared,
        })
    }

    pub fn on_message(&self, m: Message) {
        self.peer.on_message(m);
    }

    /// Changes the most the pictures may use, for the sharpness setting.
    pub fn set_most(&self, bits: u64) {
        self.shared
            .most_kbps
            .store((bits / 1_000) as u32, Ordering::Relaxed);
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.peer.close();
    }
}

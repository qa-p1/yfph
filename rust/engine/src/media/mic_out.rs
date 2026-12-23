//! From the phones' microphones to the microphone other apps see.
//!
//! Sound is worked on as it arrives, in 10 ms blocks: cleaned per phone, voice changed, mixed with
//! the soundboard and other phones, then written to the virtual microphone. While no phone speaks,
//! a timer keeps the soundboard and silence going, so that apps never wait for sound.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yfph_core::model::DeviceId;

use crate::media::clips::Clips;
use crate::media::rtc::SoundSender;
use crate::media::speaker::Speaker;
use crate::media::voice::{DriftBuffer, MicSettings, VoiceChain, BLOCK_LEN};
use crate::media::voicefx::{Voice, VoiceFx};
use crate::vmic::{VMic, VMicError};

pub type OpenMic = Arc<dyn Fn() -> Result<Box<dyn VMic>, VMicError> + Send + Sync>;

pub trait MicReport: Send + Sync {
    /// How loud a phone's cleaned voice is, 0 to 1.
    fn mic_level(&self, id: &DeviceId, rms: f32);
    fn mic_state(&self, problem: Option<VMicError>);
}

struct VoiceIn {
    chain: VoiceChain,
    fx: VoiceFx,
    /// Less than a block that waits for more.
    rest: Vec<f32>,
    /// Used when another phone sets the pace.
    mixed: DriftBuffer,
    fed: Option<Instant>,
}

impl VoiceIn {
    fn new() -> Self {
        Self {
            chain: VoiceChain::new(),
            fx: VoiceFx::new(),
            rest: Vec::with_capacity(BLOCK_LEN * 6),
            mixed: DriftBuffer::new(20),
            fed: None,
        }
    }
}

struct Inner {
    on: BTreeMap<DeviceId, (MicSettings, Voice)>,
    voices: HashMap<DeviceId, VoiceIn>,
    /// The phone whose sound sets the pace.
    pace: Option<DeviceId>,
    clips: Clips,
    mic: Option<Box<dyn VMic>>,
    retry: Option<Instant>,
    told: Option<Option<VMicError>>,
    hear_me: HashMap<DeviceId, SoundSender>,
    /// A phone being recorded to try a voice. Nobody else hears it meanwhile.
    trying: Option<(DeviceId, Vec<f32>)>,
    speaker: Option<Speaker>,
    speaker_retry: Option<Instant>,
    last_block: Instant,
    played: Instant,
    due: f64,
}

pub struct MicOut {
    inner: Mutex<Inner>,
    open: OpenMic,
    report: Arc<dyn MicReport>,
}

/// A phone that sent nothing for this long no longer sets the pace.
const GONE: Duration = Duration::from_millis(80);
const BLOCK: f64 = BLOCK_LEN as f64 / 48_000.0;

impl MicOut {
    pub fn start(open: OpenMic, report: Arc<dyn MicReport>) -> Arc<Self> {
        let me = Arc::new(Self {
            inner: Mutex::new(Inner {
                on: BTreeMap::new(),
                voices: HashMap::new(),
                pace: None,
                clips: Clips::new(),
                mic: None,
                retry: None,
                told: None,
                hear_me: HashMap::new(),
                trying: None,
                speaker: None,
                speaker_retry: None,
                last_block: Instant::now(),
                played: Instant::now(),
                due: 0.0,
            }),
            open,
            report,
        });
        let weak = Arc::downgrade(&me);
        let spawned = std::thread::Builder::new()
            .name("microphone".to_owned())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(10));
                let Some(me) = weak.upgrade() else { return };
                me.tick(Instant::now());
            });
        if let Err(e) = spawned {
            log::warn!("no thread for the microphone: {e}");
        }
        me
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Every phone whose microphone is on or coming back.
    pub fn set_on(&self, on: BTreeMap<DeviceId, (MicSettings, Voice)>) {
        let mut g = self.lock();
        g.voices.retain(|id, _| on.contains_key(id));
        g.hear_me.retain(|id, _| on.contains_key(id));
        for (id, (s, v)) in &on {
            let voice = g.voices.entry(id.clone()).or_insert_with(VoiceIn::new);
            voice.chain.set(s);
            if voice.fx.current() != v {
                voice.fx.set(v);
            }
        }
        if on.is_empty() {
            g.mic = None;
            g.told = None;
            g.pace = None;
        }
        g.on = on;
    }

    /// The phone's own processed voice goes back to its headphones.
    pub fn hear_me(&self, id: &DeviceId, to: Option<SoundSender>) {
        let mut g = self.lock();
        match to {
            Some(s) => {
                g.hear_me.insert(id.clone(), s);
            }
            None => {
                g.hear_me.remove(id);
            }
        }
    }

    /// Records a phone for a while without letting anyone hear it. `None` when its mic is off.
    /// Waits, so call it from a thread. An empty `id` means the first phone that is on.
    pub fn record(&self, id: &DeviceId, long: Duration) -> Option<Vec<f32>> {
        {
            let mut g = self.lock();
            let who = if id.is_empty() {
                g.on.keys().next().cloned()?
            } else {
                g.on.contains_key(id).then(|| id.clone())?
            };
            g.trying = Some((who, Vec::new()));
        }
        std::thread::sleep(long);
        let (_, raw) = self.lock().trying.take()?;
        (raw.len() > 4_800).then_some(raw)
    }

    /// Plays something on this computer's speakers only.
    pub fn play_here(&self, pcm: Vec<f32>) {
        let mut g = self.lock();
        if g.clips.insert_samples("*", pcm).is_ok() {
            // Louder by what the volume for yourself takes away, and never into the call.
            let _ = g.clips.play_here("*");
        }
    }

    /// Works with the sounds of the soundboard.
    pub fn clips<T>(&self, work: impl FnOnce(&mut Clips) -> T) -> T {
        work(&mut self.lock().clips)
    }

    /// How loud the soundboard is for the call and for yourself, and if it lowers your voice.
    pub fn set_clip_volumes(&self, call: f32, me: f32, duck: bool) {
        let mut g = self.lock();
        g.clips.call_volume = call.clamp(0.0, 1.0);
        g.clips.me_volume = me.clamp(0.0, 1.0);
        g.clips.duck_voice = duck;
    }

    /// A recording the way others would hear it with this voice.
    pub fn with_voice(raw: &[f32], voice: &Voice) -> Vec<f32> {
        let mut chain = VoiceChain::new();
        chain.set(&MicSettings::default());
        let mut fx = VoiceFx::new();
        fx.set(voice);
        let mut out = Vec::with_capacity(raw.len());
        for b in raw.chunks_exact(BLOCK_LEN) {
            let mut block = [0f32; BLOCK_LEN];
            block.copy_from_slice(b);
            chain.process(&mut block);
            fx.process(&mut block);
            out.extend_from_slice(&block);
        }
        out
    }

    /// Sound from a phone, 48 kHz, one channel, any length.
    pub fn feed(&self, id: &DeviceId, pcm: &[f32], now: Instant) {
        let mut levels = Vec::new();
        {
            let mut g = self.lock();
            let g = &mut *g;
            if !g.on.contains_key(id) {
                return;
            }
            let paced = g.pace.as_ref().is_some_and(|p| {
                p != id
                    && g.voices
                        .get(p)
                        .and_then(|v| v.fed)
                        .is_some_and(|t| now.duration_since(t) < GONE)
            });
            if !paced {
                g.pace = Some(id.clone());
            }
            let Some(voice) = g.voices.get_mut(id) else {
                return;
            };
            voice.fed = Some(now);
            voice.rest.extend_from_slice(pcm);
            let trying = match &mut g.trying {
                Some((who, kept)) if who == id => {
                    kept.extend_from_slice(pcm);
                    true
                }
                _ => false,
            };
            let whole = voice.rest.len() / BLOCK_LEN;
            let mut blocks: Vec<[f32; BLOCK_LEN]> = Vec::with_capacity(whole);
            for b in 0..whole {
                let mut block = [0f32; BLOCK_LEN];
                block.copy_from_slice(&voice.rest[b * BLOCK_LEN..][..BLOCK_LEN]);
                let level = voice.chain.process(&mut block);
                levels.push(level);
                voice.fx.process(&mut block);
                if trying {
                    block.fill(0.0);
                }
                blocks.push(block);
            }
            voice.rest.drain(..whole * BLOCK_LEN);
            if paced {
                for b in &blocks {
                    voice.mixed.push(b);
                }
            } else {
                for mut b in blocks {
                    if let Some(to) = g.hear_me.get_mut(id) {
                        let both: Vec<f32> = b.iter().flat_map(|&v| [v, v]).collect();
                        let _ = to.push(&both);
                    }
                    finish(g, &self.open, self.report.as_ref(), &mut b, Some(id), now);
                }
            }
        }
        for l in levels {
            self.report.mic_level(id, l);
        }
    }

    /// Keeps silence and the soundboard going while no phone speaks.
    fn tick(&self, now: Instant) {
        let mut g = self.lock();
        let g = &mut *g;
        let since = now.duration_since(g.last_block);
        let playing = g.clips.active_count() > 0;
        if (g.on.is_empty() && !playing && g.speaker.is_none()) || since < GONE {
            g.due = 0.0;
            return;
        }
        g.due = (g.due + (since - GONE).as_secs_f64()).min(0.1);
        while g.due >= BLOCK {
            g.due -= BLOCK;
            let mut b = [0f32; BLOCK_LEN];
            finish(g, &self.open, self.report.as_ref(), &mut b, None, now);
        }
        // Keep the pace of the clock, but stay in the "nobody speaks" state.
        g.last_block = now.checked_sub(GONE).unwrap_or(now);
    }
}

fn finish(
    g: &mut Inner,
    open: &OpenMic,
    report: &dyn MicReport,
    block: &mut [f32; BLOCK_LEN],
    from: Option<&DeviceId>,
    now: Instant,
) {
    g.last_block = now;
    let mut other = [0f32; BLOCK_LEN];
    let mut mixed = false;
    for (id, v) in &mut g.voices {
        if Some(id) == from || v.fed.is_none_or(|t| now.duration_since(t) > GONE) {
            continue;
        }
        v.mixed.pull(&mut other);
        for (a, b) in block.iter_mut().zip(&other) {
            *a += b;
        }
        mixed = true;
    }
    if mixed {
        for s in block.iter_mut() {
            *s = soft_limit(*s);
        }
    }
    let mut me = [0f32; BLOCK_LEN];
    let playing = g.clips.active_count() > 0;
    if playing {
        g.clips.mix(block, &mut me);
        to_speaker(g, &me);
        g.played = now;
    } else if g.speaker.is_some() {
        // Let the last bit play out before the speakers close.
        if now.duration_since(g.played) < Duration::from_secs(1) {
            to_speaker(g, &me);
        } else {
            g.speaker = None;
        }
    }
    if g.on.is_empty() {
        return;
    }
    if g.mic.is_none() && g.retry.is_none_or(|t| now >= t) {
        match open() {
            Ok(m) => {
                g.mic = Some(m);
                g.retry = None;
                tell(g, report, None);
            }
            Err(e) => {
                g.retry = Some(now + Duration::from_secs(3));
                tell(g, report, Some(e));
            }
        }
    }
    if let Some(m) = g.mic.as_mut() {
        if let Err(e) = m.push(block) {
            log::warn!("virtual microphone: {e}");
            g.mic = None;
            g.retry = Some(now + Duration::from_secs(1));
        }
    }
}

fn to_speaker(g: &mut Inner, me: &[f32]) {
    if g.speaker.is_none() && g.speaker_retry.is_none_or(|t| Instant::now() >= t) {
        match Speaker::open() {
            Ok(s) => g.speaker = Some(s),
            Err(e) => {
                log::warn!("speakers: {e}");
                g.speaker_retry = Some(Instant::now() + Duration::from_secs(10));
            }
        }
    }
    if let Some(s) = &g.speaker {
        s.push_mono(me);
    }
}

fn tell(g: &mut Inner, report: &dyn MicReport, problem: Option<VMicError>) {
    if g.told.as_ref() != Some(&problem) {
        g.told = Some(problem.clone());
        report.mic_state(problem);
    }
}

fn soft_limit(s: f32) -> f32 {
    if s.abs() <= 0.85 {
        return s;
    }
    s.signum() * (0.85 + 0.13 * ((s.abs() - 0.85) / 0.13).tanh())
}

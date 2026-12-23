//! The soundboard, the volumes of this computer and what is playing on it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::watch::Watched;
use super::{failed, files, flag, in_background, number, text, Feature, Talk, Who};
use crate::apps::{audio, playing};
use crate::media::decode::load_mono;
use crate::media::host::MediaHost;
use crate::media::mic_out::MicOut;
use crate::session::{load_json_or_default, write_json_atomic};

/// One button of the soundboard.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Pad {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub page: String,
    #[serde(default)]
    pub tone: String,
    #[serde(default, rename = "loop")]
    pub looped: bool,
    #[serde(default = "full")]
    pub volume: f32,
    /// Keys on the computer that play it: USB key codes with commas between, like `224,226,30`.
    #[serde(default)]
    pub keys: String,
    /// Only own sounds have a file.
    #[serde(default)]
    pub file: Option<String>,
}

fn full() -> f32 {
    1.0
}

/// What the person changed. Built-in sounds stay in the app.
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    changed: Vec<Pad>,
    #[serde(default)]
    hidden: Vec<String>,
}

const FILE: &str = "sounds.json";

pub struct Sounds {
    talk: Talk,
    built_in: Vec<Pad>,
    assets: PathBuf,
    saved: Mutex<Saved>,
    mic: Weak<MicOut>,
    page: Mutex<Option<Arc<Watched>>>,
    /// Sounds that plugins bring, with their files.
    more: Mutex<Vec<(Pad, PathBuf)>>,
    changed: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl Sounds {
    pub fn new(talk: &Talk, assets: PathBuf, mic: &Arc<MicOut>) -> Arc<Self> {
        let built_in = std::fs::read_to_string(assets.join("pads.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let me = Arc::new(Self {
            talk: talk.clone(),
            built_in,
            assets,
            saved: Mutex::new(load_json_or_default(&talk.dir, FILE)),
            mic: Arc::downgrade(mic),
            page: Mutex::new(None),
            more: Mutex::default(),
            changed: std::sync::OnceLock::new(),
        });
        let weak = Arc::downgrade(&me);
        let page = Watched::new(talk, "sounds", Duration::from_millis(250), move || {
            weak.upgrade().map_or(Value::Null, |m| m.show())
        });
        *me.page.lock().unwrap_or_else(|e| e.into_inner()) = Some(page);
        me
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Saved> {
        self.saved.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn page(&self) -> Option<Arc<Watched>> {
        self.page.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Called when a sound was changed, added or taken away.
    pub fn on_change(&self, f: Box<dyn Fn() + Send + Sync>) {
        let _ = self.changed.set(f);
    }

    /// The sounds of all plugins that run now.
    pub fn set_more(&self, more: Vec<(Pad, PathBuf)>) {
        *self.more.lock().unwrap_or_else(|e| e.into_inner()) = more;
        self.poke();
    }

    pub fn pads(&self) -> Vec<Pad> {
        let g = self.lock();
        let more = self.more.lock().unwrap_or_else(|e| e.into_inner());
        let more = more
            .iter()
            .map(|(p, _)| p)
            .filter(|p| !g.hidden.contains(&p.id));
        let built_in = self
            .built_in
            .iter()
            .filter(|p| !g.hidden.contains(&p.id))
            .map(|p| g.changed.iter().find(|c| c.id == p.id).unwrap_or(p));
        let own = g.changed.iter().filter(|p| p.file.is_some());
        built_in.chain(own).chain(more).cloned().collect()
    }

    fn show(&self) -> Value {
        let playing: Vec<Value> = self
            .mic
            .upgrade()
            .map(|m| m.clips(|c| c.playing()))
            .unwrap_or_default()
            .into_iter()
            .map(|(id, at)| json!({ "id": id, "at": (at * 100.0).round() / 100.0 }))
            .collect();
        json!({ "pads": self.pads(), "playing": playing })
    }

    /// Plays a sound, or stops it when it plays already. The first time it is read from the disk.
    pub fn tap(&self, id: &str) -> Result<(), AppFailure> {
        let mic = self
            .mic
            .upgrade()
            .ok_or_else(|| AppFailure::of(FailureCode::NotSupported))?;
        let pad = self
            .pads()
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| failed(FailureCode::NotFound, "That sound is gone."))?;
        let plays = mic.clips(|c| c.playing().iter().any(|(i, _)| i == id));
        if plays {
            mic.clips(|c| c.stop(id));
            self.poke();
            return Ok(());
        }
        let say = |e: String| failed(FailureCode::NotFound, e);
        if !mic.clips(|c| c.has(id)) {
            let path = match &pad.file {
                Some(f) => self.talk.dir.join("sounds").join(f),
                None => self
                    .more
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .find(|(p, _)| p.id == id)
                    .map_or_else(|| self.assets.join(format!("{id}.wav")), |(_, f)| f.clone()),
            };
            let samples = load_mono(&path, 300).map_err(say)?;
            mic.clips(|c| c.insert_samples(id, samples)).map_err(say)?;
        }
        mic.clips(|c| c.play(id, pad.volume, pad.looped))
            .map_err(say)?;
        self.poke();
        Ok(())
    }

    pub fn stop_all(&self) {
        if let Some(m) = self.mic.upgrade() {
            m.clips(|c| c.stop_all());
        }
        self.poke();
    }

    fn poke(&self) {
        if let Some(p) = self.page() {
            p.poke();
        }
    }

    fn save(&self, g: &Saved) -> Result<(), AppFailure> {
        write_json_atomic(&self.talk.dir, FILE, g).map_err(AppFailure::from)?;
        if let Some(f) = self.changed.get() {
            f();
        }
        Ok(())
    }

    fn put(&self, v: &JsonMap) -> Result<Value, AppFailure> {
        let mut pad: Pad = v
            .get("pad")
            .and_then(|p| serde_json::from_value(p.clone()).ok())
            .ok_or_else(|| AppFailure::of(FailureCode::NotFound))?;
        pad.volume = pad.volume.clamp(0.0, 2.0);
        let upload = text(v, "upload");
        if !upload.is_empty() {
            let name = files::take(
                &self.talk,
                upload,
                &self.talk.dir.join("sounds"),
                text(v, "name"),
            )?;
            // Read it now, so that a file that does not work says so at once.
            if let Err(why) = load_mono(&name, 300) {
                let _ = std::fs::remove_file(&name);
                return Err(failed(FailureCode::Refused, why));
            }
            pad.file = name.file_name().map(|n| n.to_string_lossy().into_owned());
            if let Some(m) = self.mic.upgrade() {
                m.clips(|c| c.forget(&pad.id));
            }
        } else if self.built_in.iter().all(|p| p.id != pad.id) {
            // The file of a pad never comes from outside.
            pad.file = self
                .lock()
                .changed
                .iter()
                .find(|p| p.id == pad.id)
                .and_then(|p| p.file.clone());
            if pad.file.is_none() {
                return Err(AppFailure::of(FailureCode::NotFound));
            }
        } else {
            pad.file = None;
        }
        {
            let mut g = self.lock();
            match g.changed.iter_mut().find(|p| p.id == pad.id) {
                Some(p) => *p = pad,
                None => g.changed.push(pad),
            }
            self.save(&g)?;
        }
        self.poke();
        Ok(Value::Null)
    }

    fn drop_pad(&self, id: &str) -> Result<Value, AppFailure> {
        {
            let mut g = self.lock();
            if let Some(f) = g
                .changed
                .iter()
                .find(|p| p.id == id)
                .and_then(|p| p.file.clone())
            {
                let _ = std::fs::remove_file(self.talk.dir.join("sounds").join(f));
            }
            g.changed.retain(|p| p.id != id);
            if self.built_in.iter().any(|p| p.id == id) && !g.hidden.iter().any(|h| h == id) {
                g.hidden.push(id.to_owned());
            }
            self.save(&g)?;
        }
        if let Some(m) = self.mic.upgrade() {
            m.clips(|c| {
                c.stop(id);
                c.forget(id);
            });
        }
        self.poke();
        Ok(Value::Null)
    }
}

/// The part that listens; [`Sounds`] itself is also used by deck buttons and keys.
pub struct SoundsFeature(pub Arc<Sounds>);

impl Feature for SoundsFeature {
    fn topic(&self) -> &'static str {
        "sounds"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let me = Arc::clone(&self.0);
        match topic {
            "sounds" => {
                if let Some(p) = me.page() {
                    p.on(from, &v);
                }
            }
            "sounds.stop" => me.stop_all(),
            "sounds.tap" => in_background(&self.0.talk, from, topic, v, move |v| {
                me.tap(text(v, "id")).map(|()| Value::Null)
            }),
            "sounds.put" => in_background(&self.0.talk, from, topic, v, move |v| me.put(v)),
            "sounds.drop" => {
                in_background(&self.0.talk, from, topic, v, move |v| {
                    me.drop_pad(text(v, "id"))
                });
            }
            "sounds.reset" => in_background(&self.0.talk, from, topic, v, move |_| {
                {
                    let mut g = me.lock();
                    g.hidden.clear();
                    g.changed.retain(|p| p.file.is_some());
                    me.save(&g)?;
                }
                me.poke();
                Ok(Value::Null)
            }),
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        if let Some(p) = self.0.page() {
            p.gone(who);
        }
    }
}

/// Volumes: everything, each app, the speakers to use, and the computer's own microphone.
pub struct Mixer {
    talk: Talk,
    page: Arc<Watched>,
}

fn show_mixer() -> Value {
    let (volume, muted) = audio::volume().unwrap_or((0.0, true));
    let apps = audio::apps();
    json!({
        "volume": (volume * 100.0).round() / 100.0,
        "muted": muted,
        "outputs": audio::outputs().unwrap_or_default(),
        "mic_muted": audio::mic_muted().ok().flatten(),
        "why": apps.as_ref().err(),
        "apps": apps.unwrap_or_default(),
    })
}

impl Mixer {
    pub fn new(talk: &Talk) -> Self {
        Self {
            talk: talk.clone(),
            page: Watched::new(talk, "mixer", Duration::from_secs(1), show_mixer),
        }
    }
}

impl Feature for Mixer {
    fn topic(&self) -> &'static str {
        "mixer"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let page = Arc::clone(&self.page);
        let t = topic.to_owned();
        if topic == "mixer" {
            self.page.on(from, &v);
            return;
        }
        in_background(&self.talk, from, topic, v, move |v| {
            let got = match t.as_str() {
                "mixer.app" => audio::set_app(
                    text(v, "id"),
                    number(v, "volume").unwrap_or(1.0) as f32,
                    flag(v, "muted"),
                ),
                "mixer.all" => audio::set_volume(number(v, "volume").unwrap_or(0.5) as f32),
                "mixer.mute" => audio::set_muted(flag(v, "muted")),
                "mixer.output" => audio::use_output(text(v, "id")),
                "mixer.mic" => audio::set_mic_muted(flag(v, "muted")),
                _ => Ok(()),
            };
            page.poke();
            got.map(|()| Value::Null)
                .map_err(|e| failed(FailureCode::Refused, e))
        });
    }

    fn on_gone(&self, who: &Who) {
        self.page.gone(who);
    }
}

/// What plays on this computer.
pub struct NowPlaying(Arc<Watched>);

impl NowPlaying {
    pub fn new(talk: &Talk) -> Self {
        Self(Watched::new(
            talk,
            "playing",
            Duration::from_millis(1500),
            || playing::now().map_or(json!({}), |p| json!(p)),
        ))
    }
}

impl Feature for NowPlaying {
    fn topic(&self) -> &'static str {
        "playing"
    }

    fn on_tell(&self, from: &Who, _: &str, v: JsonMap) {
        self.0.on(from, &v);
        self.0.poke();
    }

    fn on_gone(&self, who: &Who) {
        self.0.gone(who);
    }
}

/// `speakers.align`: the phone that asks listens while all phones play a tone in turn.
pub struct Speakers {
    talk: Talk,
    host: Weak<MediaHost>,
}

impl Speakers {
    pub fn new(talk: &Talk, host: &Arc<MediaHost>) -> Self {
        Self {
            talk: talk.clone(),
            host: Arc::downgrade(host),
        }
    }
}

impl Feature for Speakers {
    fn topic(&self) -> &'static str {
        "speakers"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let (host, who) = (self.host.clone(), from.clone());
        in_background(&self.talk, from, topic, v, move |_| {
            let host = host
                .upgrade()
                .ok_or_else(|| AppFailure::of(FailureCode::NotSupported))?;
            host.line_up(&who).map(|n| json!({ "phones": n }))
        });
    }
}

/// "Hear it first": four seconds of your voice, changed, played back only to you.
pub struct HearFirst {
    talk: Talk,
    mic: Weak<MicOut>,
}

impl HearFirst {
    pub fn new(talk: &Talk, mic: &Arc<MicOut>) -> Self {
        Self {
            talk: talk.clone(),
            mic: Arc::downgrade(mic),
        }
    }
}

impl Feature for HearFirst {
    fn topic(&self) -> &'static str {
        "voice"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let (mic, who, talk) = (self.mic.clone(), from.clone(), self.talk.clone());
        in_background(&self.talk, from, topic, v, move |v| {
            let voice = v
                .get("voice")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .ok_or_else(|| AppFailure::of(FailureCode::NotFound))?;
            let mic = mic
                .upgrade()
                .ok_or_else(|| AppFailure::of(FailureCode::NotSupported))?;
            talk.tell(&who, "voice", json!({ "now": "record" }));
            let raw = mic
                .record(&who, Duration::from_secs(4))
                .ok_or_else(|| failed(FailureCode::NotSupported, "Turn the mic on first."))?;
            let done = MicOut::with_voice(&raw, &voice);
            if who.is_empty() {
                mic.play_here(done);
            } else {
                files::send(&talk, &who, "voice", "try", &wav(&done));
            }
            Ok(Value::Null)
        });
    }
}

/// 48 kHz, one channel, as a file that every phone can play.
pub fn wav(pcm: &[f32]) -> Vec<u8> {
    let bytes = pcm.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(48_000u32.to_le_bytes());
    out.extend(96_000u32.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for s in pcm {
        out.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    out
}

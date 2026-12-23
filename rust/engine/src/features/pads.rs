//! Music pads: sixteen pads, a piano and two decks on the phone, sound and MIDI on this computer.
//!
//! `pads.hit` comes for every finger, so it goes to one thread that also keeps the beat.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::watch::Watched;
use super::{failed, files, flag, in_background, number, text, Feature, Talk, Who};
use crate::music::band::{side_of_key, Band};
use crate::music::decks::Track;
use crate::music::midi::{Port, Ports};
use crate::music::speaker::Fill;
use crate::music::take::Take;
use crate::music::{self, note_name, synth, Scale, BASS, BEAT, DRUMS, EFFECTS, LOOP, PADS, PIANO};
use crate::session::{load_json_or_default, write_json_atomic};

const FILE: &str = "pads.json";
/// Our own port, which other programs see as `yfph`.
const OWN: &str = "own";
const SONGS: [&str; 7] = [".mp3", ".m4a", ".flac", ".ogg", ".wav", ".aac", ".oga"];
const MOST_SONGS: usize = 20_000;

/// Opens the speakers. The sound stops when the box is dropped.
pub type OpenSound = Box<dyn Fn(Fill) -> Result<Box<dyn Send>, String> + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Knobs {
    filter: f32,
    reverb: f32,
    tempo: f32,
    snap: bool,
    root: u8,
    scale: Scale,
    /// Whether this computer plays the notes itself.
    sound: bool,
    /// `own`, the name of a port, or nothing for none.
    port: Option<String>,
}

impl Default for Knobs {
    fn default() -> Self {
        Self {
            filter: 0.0,
            reverb: 0.22,
            tempo: 120.0,
            snap: true,
            root: 0,
            scale: Scale::Minor,
            sound: true,
            port: None,
        }
    }
}

impl Knobs {
    fn note(&self, note: u8) -> u8 {
        if self.snap {
            self.scale.snap(self.root, note)
        } else {
            note
        }
    }

    fn of_pad(&self, at: usize) -> (u8, u8) {
        let p = &PADS[at];
        // Drums and effects are sounds, not notes.
        let note = if p.channel == BASS {
            self.note(p.note)
        } else {
            p.note
        };
        (p.channel, note)
    }

    fn pad_name(&self, at: usize) -> String {
        match self.of_pad(at) {
            (BASS, n) => format!("Bass {}", note_name(n)),
            _ => PADS[at].name.to_owned(),
        }
    }
}

/// Who holds something, and what: `p3` is a pad, `k60` a key, `b2` a step of the beat.
type Holder = (Who, String);

#[derive(Default)]
struct Inner {
    knobs: Knobs,
    port: Option<Box<dyn Port>>,
    midi_error: Option<String>,
    sound: Option<Box<dyn Send>>,
    sound_error: Option<String>,
    quiet_since: Option<Instant>,
    held: HashMap<Holder, (u8, u8)>,
    /// Every note that is on, with the one who pressed it last. So on and off always come in pairs.
    on: HashMap<(u8, u8), Holder>,
    take: Option<Take>,
    kept: Option<String>,
    beat: bool,
    sounds: HashMap<(u8, u8), Arc<Vec<f32>>>,
    names: [Option<String>; 2],
    loading: [bool; 2],
}

enum Job {
    Down(Holder, Hit, f32),
    Up(Holder),
    Gone(Who),
    Beat(bool),
    Set(JsonMap),
    Deck(JsonMap),
}

#[derive(Clone, Copy)]
enum Hit {
    Pad(usize),
    Key(u8),
}

pub struct Pads {
    talk: Talk,
    page: Arc<Watched>,
    inner: Mutex<Inner>,
    band: Arc<Mutex<Band>>,
    ports: Box<dyn Ports>,
    speakers: OpenSound,
    jobs: Mutex<Sender<Job>>,
    music: Option<PathBuf>,
    songs: Mutex<Option<(Instant, Vec<Song>)>>,
}

#[derive(Clone)]
struct Song {
    path: PathBuf,
    name: String,
    folder: String,
}

/// Voices of the piano and the pads are told apart by their note.
fn tag(channel: u8, note: u8) -> u64 {
    u64::from(channel) << 8 | u64::from(note)
}

fn collect(dir: &Path, deep: usize, to: &mut Vec<Song>, called: Option<&str>) {
    let Ok(all) = std::fs::read_dir(dir) else {
        return;
    };
    let folder = called.map_or_else(
        || {
            let name = dir.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        },
        str::to_owned,
    );
    for e in all.flatten() {
        if to.len() >= MOST_SONGS {
            return;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(kind) = e.file_type() else { continue };
        if name.starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            if deep > 0 {
                collect(&e.path(), deep - 1, to, None);
            }
        } else if SONGS.iter().any(|x| name.to_lowercase().ends_with(x)) {
            let stem = name.rsplit_once('.').map_or(name.as_str(), |n| n.0);
            to.push(Song {
                path: e.path(),
                name: stem.to_owned(),
                folder: folder.clone(),
            });
        }
    }
}

impl Pads {
    pub fn new(
        talk: &Talk,
        ports: Box<dyn Ports>,
        speakers: OpenSound,
        music: Option<PathBuf>,
    ) -> Arc<Self> {
        let (tx, rx) = std::sync::mpsc::channel();
        let me = Arc::new_cyclic(|weak: &Weak<Self>| {
            let w = weak.clone();
            let page = Watched::new(talk, "pads", Duration::from_millis(120), move || {
                w.upgrade().map_or(Value::Null, |m| m.show())
            });
            Self {
                talk: talk.clone(),
                page,
                inner: Mutex::new(Inner {
                    knobs: load_json_or_default(&talk.dir, FILE),
                    ..Default::default()
                }),
                band: Arc::default(),
                ports,
                speakers,
                jobs: Mutex::new(tx),
                music,
                songs: Mutex::default(),
            }
        });
        me.turn_knobs();
        let weak = Arc::downgrade(&me);
        let thread = std::thread::Builder::new().name("beat".to_owned());
        if let Err(e) = thread.spawn(move || work(&weak, &rx)) {
            log::warn!("no thread for the pads: {e}");
        }
        me
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn band(&self) -> MutexGuard<'_, Band> {
        self.band.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn job(&self, j: Job) {
        let _ = self.jobs.lock().unwrap_or_else(|e| e.into_inner()).send(j);
    }

    fn turn_knobs(&self) {
        let k = self.lock().knobs.clone();
        let mut b = self.band();
        (b.filter, b.reverb) = (k.filter, k.reverb);
    }

    fn port_name(&self, k: &Knobs) -> Option<String> {
        match k.port.as_deref() {
            Some("") => None,
            Some(OWN) | None if self.ports.own() => Some(OWN.to_owned()),
            Some(OWN) | None => None,
            Some(n) => Some(n.to_owned()),
        }
    }

    /// Opens what the page needs: the port for other programs.
    fn wake(&self) {
        let mut g = self.lock();
        if g.port.is_some() {
            return;
        }
        let Some(name) = self.port_name(&g.knobs) else {
            g.midi_error = None;
            return;
        };
        match self.ports.open(Some(name.as_str()).filter(|n| *n != OWN)) {
            Ok(p) => {
                g.port = Some(p);
                g.midi_error = None;
            }
            Err(e) => g.midi_error = Some(e),
        }
    }

    fn need_sound(&self, g: &mut Inner) {
        g.quiet_since = None;
        if g.sound.is_some() {
            return;
        }
        let band = Arc::clone(&self.band);
        let fill: Fill =
            Box::new(move |out| band.lock().unwrap_or_else(|e| e.into_inner()).fill(out));
        match (self.speakers)(fill) {
            Ok(s) => {
                g.sound = Some(s);
                g.sound_error = None;
            }
            Err(e) => g.sound_error = Some(e),
        }
    }

    fn send(g: &mut Inner, msg: [u8; 3]) {
        if let Some(p) = &mut g.port {
            p.send(&msg);
        }
        // Knobs are not part of a take, only notes.
        if let Some(t) = g.take.as_mut().filter(|_| msg[0] < 0xa0) {
            t.push(msg);
        }
    }

    fn down(&self, who: Holder, hit: Hit, v: f32) {
        self.up(&who);
        let mut g = self.lock();
        let (channel, note) = match hit {
            Hit::Pad(p) => g.knobs.of_pad(p),
            Hit::Key(k) => (PIANO, g.knobs.note(k)),
        };
        if g.on.remove(&(channel, note)).is_some() {
            Self::send(&mut g, [0x80 | channel, note, 0]);
        }
        let v = v.clamp(0.05, 1.0);
        Self::send(&mut g, [0x90 | channel, note, (v * 127.0).round() as u8]);
        g.on.insert((channel, note), who.clone());
        g.held.insert(who, (channel, note));
        if !g.knobs.sound {
            return;
        }
        let pcm = match hit {
            // It lasts one bar, so it depends on the tempo.
            Hit::Pad(14) => Arc::new(synth::pad(14, note, g.knobs.tempo)),
            _ => {
                let new = || {
                    Arc::new(match hit {
                        Hit::Pad(p) => synth::pad(p, note, 120.0),
                        Hit::Key(_) => synth::piano(note),
                    })
                };
                Arc::clone(g.sounds.entry((channel, note)).or_insert_with(new))
            }
        };
        self.need_sound(&mut g);
        drop(g);
        let side = match hit {
            Hit::Pad(p) if PADS[p].channel == DRUMS => {
                [0.0, 0.0, 0.3, -0.2, -0.3, 0.2, -0.35, 0.3][p]
            }
            Hit::Pad(_) => 0.0,
            Hit::Key(_) => side_of_key(note),
        };
        let mut b = self.band();
        if !matches!(hit, Hit::Pad(p) if PADS[p].channel == DRUMS) {
            b.let_go(tag(channel, note));
        }
        b.start(pcm, v.powf(1.4), side, tag(channel, note));
    }

    fn up(&self, who: &Holder) {
        let mut g = self.lock();
        let Some(n) = g.held.remove(who) else { return };
        if g.on.get(&n) != Some(who) {
            return;
        }
        g.on.remove(&n);
        Self::send(&mut g, [0x80 | n.0, n.1, 0]);
        drop(g);
        // A drum rings out, and so does the drop.
        if n.0 != DRUMS && n != (EFFECTS, PADS[11].note) {
            self.band().let_go(tag(n.0, n.1));
        }
    }

    fn gone(&self, who: &Who) {
        let mine: Vec<Holder> = {
            let g = self.lock();
            let all = g.held.keys();
            all.filter(|h| h.0 == *who && !h.1.starts_with('b'))
                .cloned()
                .collect()
        };
        for h in mine {
            self.up(&h);
        }
    }

    /// One twenty-fourth of a beat. Other programs count them to know the tempo.
    fn tick(&self, n: u64) {
        let beat = {
            let mut g = self.lock();
            if let Some(p) = &mut g.port {
                p.send(&[0xf8]);
            }
            g.beat
        };
        if beat && n.is_multiple_of(6) {
            let now = (n / 6 % 16) as usize;
            self.end_step();
            for p in BEAT[now] {
                let loud = if now.is_multiple_of(4) { 0.85 } else { 0.6 };
                self.down((Who::default(), format!("b{p}")), Hit::Pad(*p), loud);
            }
        }
    }

    fn end_step(&self) {
        for p in 0..16 {
            self.up(&(Who::default(), format!("b{p}")));
        }
    }

    fn set_beat(&self, on: bool) {
        {
            let mut g = self.lock();
            if g.beat == on {
                return;
            }
            g.beat = on;
            if let Some(p) = &mut g.port {
                p.send(&[if on { 0xfa } else { 0xfc }]);
            }
        }
        if !on {
            self.end_step();
        }
        self.page.poke();
    }

    /// Closes the speakers when nobody plays, and the port when nobody has the page open.
    fn rest(&self) {
        let watched = self.page.watched();
        let mut g = self.lock();
        if g.sound.is_some() {
            if !self.band().is_quiet() {
                g.quiet_since = None;
            } else if g.quiet_since.get_or_insert_with(Instant::now).elapsed()
                > Duration::from_secs(if watched { 60 } else { 5 })
            {
                let old = g.sound.take();
                drop(g);
                drop(old);
                return;
            }
        }
        if !watched && !g.beat && g.take.is_none() && g.on.is_empty() {
            g.port = None;
        }
    }

    fn show(&self) -> Value {
        let g = self.lock();
        let k = &g.knobs;
        let decks: Vec<Value> = {
            let b = self.band();
            let show = |i: usize| {
                let mut v = b.decks[i].show();
                v["title"] = json!(g.names[i]);
                v["loading"] = json!(g.loading[i]);
                v
            };
            vec![show(0), show(1)]
        };
        let port = self.port_name(k);
        json!({
            "pads": (0..16).map(|i| json!({
                "name": k.pad_name(i), "tone": PADS[i].tone,
            })).collect::<Vec<_>>(),
            "filter": k.filter, "reverb": k.reverb, "tempo": k.tempo,
            "snap": k.snap, "root": k.root, "scale": k.scale,
            "scale_name": format!("{} {}", note_name(k.root), scale_name(k.scale)),
            "steps": k.scale.steps().iter().map(|s| (s + k.root) % 12).collect::<Vec<_>>(),
            "sound": k.sound, "sound_error": g.sound_error.as_ref().filter(|_| k.sound),
            "port": port, "own": self.ports.own(), "midi": g.port.is_some(),
            "midi_error": g.midi_error,
            "beat": g.beat, "rec": g.take.as_ref().map(Take::secs), "kept": g.kept,
            "decks": decks, "cross": self.band().cross,
        })
    }

    fn set(&self, v: &JsonMap) {
        let new_port = {
            let mut g = self.lock();
            let old = g.knobs.clone();
            let k = &mut g.knobs;
            let part = |key: &str| number(v, key).map(|n| n.clamp(0.0, 1.0) as f32);
            k.filter = part("filter").unwrap_or(k.filter);
            k.reverb = part("reverb").unwrap_or(k.reverb);
            if let Some(t) = number(v, "tempo") {
                k.tempo = t.clamp(40.0, 240.0).round() as f32;
            }
            if let Some(r) = number(v, "root") {
                k.root = r.clamp(0.0, 11.0) as u8;
            }
            if let Some(s) = v
                .get("scale")
                .and_then(|s| serde_json::from_value(s.clone()).ok())
            {
                k.scale = s;
            }
            let yes = |key: &str, or: bool| v.get(key).and_then(Value::as_bool).unwrap_or(or);
            k.snap = yes("snap", k.snap);
            k.sound = yes("sound", k.sound);
            if let Some(p) = v.get("port").and_then(Value::as_str) {
                k.port = Some(p.to_owned());
            }
            let k = k.clone();
            for (was, is, knob) in [(old.filter, 1.0 - k.filter, 74), (old.reverb, k.reverb, 91)] {
                let moved = if knob == 74 {
                    was != k.filter
                } else {
                    was != is
                };
                for channel in [PIANO, BASS, EFFECTS, DRUMS] {
                    if moved {
                        let to = (is * 127.0).round() as u8;
                        Self::send(&mut g, [0xb0 | channel, knob, to]);
                    }
                }
            }
            if k != old {
                if let Err(e) = write_json_atomic(&self.talk.dir, FILE, &k) {
                    log::warn!("pads: {e}");
                }
            }
            let other = k.port != old.port;
            if other {
                // Nothing may keep sounding in the program that is left.
                let on: Vec<(u8, u8)> = g.on.keys().copied().collect();
                if let Some(p) = &mut g.port {
                    for (c, n) in on {
                        p.send(&[0x80 | c, n, 0]);
                    }
                }
                g.port = None;
            }
            other
        };
        if let Some(c) = number(v, "cross") {
            self.band().cross = c.clamp(0.0, 1.0) as f32;
        }
        self.turn_knobs();
        if new_port {
            self.wake();
        }
        self.page.poke();
    }

    fn record(&self, on: bool) -> Result<Value, AppFailure> {
        let take = {
            let mut g = self.lock();
            if on {
                let tempo = g.knobs.tempo;
                g.take.get_or_insert_with(|| Take::new(tempo));
                g.kept = None;
                drop(g);
                self.page.poke();
                return Ok(Value::Null);
            }
            let Some(mut t) = g.take.take() else {
                return Ok(Value::Null);
            };
            t.end();
            t
        };
        self.page.poke();
        if take.is_empty() {
            return Err(failed(
                FailureCode::NotFound,
                "Nothing was played, so there is no file.",
            ));
        }
        let io = |e: std::io::Error| failed(FailureCode::NotFound, format!("Not saved: {e}"));
        let dir = self
            .music
            .as_ref()
            .map_or_else(|| self.talk.dir.join("music"), |m| m.join("yfph"));
        std::fs::create_dir_all(&dir).map_err(io)?;
        let name = format!("Pads {}.mid", chrono::Local::now().format("%Y-%m-%d %H.%M"));
        let path = files::free_path(&dir, &name);
        std::fs::write(&path, take.file()).map_err(io)?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.lock().kept = Some(name.clone().into_owned());
        self.page.poke();
        Ok(json!({ "name": name }))
    }

    fn all_songs(&self) -> Vec<Song> {
        let mut g = self.songs.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, all)) = &*g {
            if at.elapsed() < Duration::from_secs(60) {
                return all.clone();
            }
        }
        let mut all = Vec::new();
        collect(
            &self.talk.dir.join("songs"),
            0,
            &mut all,
            Some("From a phone"),
        );
        if let Some(m) = &self.music {
            collect(m, 5, &mut all, None);
        }
        all.sort_by_cached_key(|s| s.name.to_lowercase());
        *g = Some((Instant::now(), all.clone()));
        all
    }

    fn find_songs(&self, find: &str) -> Value {
        let words: Vec<String> = find
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let all = self.all_songs();
        let songs: Vec<Value> = all
            .iter()
            .filter(|s| {
                let hay = format!("{} {}", s.name, s.folder).to_lowercase();
                words.iter().all(|w| hay.contains(w))
            })
            .take(200)
            .map(|s| json!({ "id": s.path.to_string_lossy(), "name": s.name, "folder": s.folder }))
            .collect();
        json!({ "songs": songs, "any": !all.is_empty() })
    }

    fn load(&self, v: &JsonMap) -> Result<Value, AppFailure> {
        let i = number(v, "deck").unwrap_or(0.0).clamp(0.0, 1.0) as usize;
        let upload = text(v, "upload");
        let song = if upload.is_empty() {
            // Only what is in the list, so that a phone cannot name any other file.
            let id = text(v, "id");
            self.all_songs()
                .into_iter()
                .find(|s| s.path.to_string_lossy() == id)
                .ok_or_else(|| failed(FailureCode::NotFound, "That song is gone."))?
        } else {
            let dir = self.talk.dir.join("songs");
            let path = files::take(&self.talk, upload, &dir, text(v, "name"))?;
            *self.songs.lock().unwrap_or_else(|e| e.into_inner()) = None;
            Song {
                name: path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                folder: String::new(),
                path,
            }
        };
        self.lock().loading[i] = true;
        self.page.poke();
        let got = Track::load(&song.path);
        let mut g = self.lock();
        g.loading[i] = false;
        let track = match got {
            Ok(t) => t,
            Err(why) => {
                if !upload.is_empty() {
                    let _ = std::fs::remove_file(&song.path);
                }
                return Err(failed(FailureCode::Refused, why));
            }
        };
        g.names[i] = Some(song.name);
        drop(g);
        self.band().decks[i].load(Some(Arc::new(track)));
        self.page.poke();
        Ok(Value::Null)
    }

    fn deck(&self, v: &JsonMap) {
        let i = number(v, "deck").unwrap_or(0.0).clamp(0.0, 1.0) as usize;
        let n = number(v, "v").unwrap_or(0.0);
        let plays = {
            let mut b = self.band();
            let [left, right] = &mut b.decks;
            let (d, other) = if i == 0 { (left, right) } else { (right, left) };
            match text(v, "do") {
                "play" => d.play(true),
                "pause" => d.play(false),
                "cue" => d.cue(),
                "seek" => d.seek(n),
                "speed" => d.set_speed(n),
                "nudge" => d.nudge(n.clamp(-2.0, 2.0)),
                "round" => d.go_round(n.clamp(0.0, 32.0)),
                "volume" => d.volume = n.clamp(0.0, 1.0) as f32,
                "sync" => d.sync(other),
                "eject" => {
                    d.load(None);
                    drop(b);
                    self.lock().names[i] = None;
                    self.page.poke();
                    return;
                }
                _ => {}
            }
            b.decks[i].plays
        };
        if plays {
            let mut g = self.lock();
            self.need_sound(&mut g);
        }
        self.page.poke();
    }
}

fn scale_name(s: Scale) -> &'static str {
    Scale::ALL
        .iter()
        .find(|(k, _)| *k == s)
        .map_or("", |(_, n)| n)
}

fn work(me: &Weak<Pads>, rx: &Receiver<Job>) {
    let (mut next, mut n, mut looked) = (Instant::now(), 0u64, Instant::now());
    loop {
        let wait = next.saturating_duration_since(Instant::now());
        let job = rx.recv_timeout(wait.min(Duration::from_millis(200)));
        let Some(me) = me.upgrade() else { return };
        match job {
            Ok(Job::Down(who, Hit::Pad(LOOP), _)) => {
                let on = !me.lock().beat;
                log::debug!("beat by {}: {on}", who.0);
                (next, n) = (Instant::now(), 0);
                me.set_beat(on);
            }
            Ok(Job::Down(who, hit, v)) => me.down(who, hit, v),
            Ok(Job::Up(who)) => me.up(&who),
            Ok(Job::Gone(who)) => me.gone(&who),
            Ok(Job::Beat(on)) => me.set_beat(on),
            Ok(Job::Set(v)) => me.set(&v),
            Ok(Job::Deck(v)) => me.deck(&v),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let (tempo, needed) = {
            let g = me.lock();
            (f64::from(g.knobs.tempo), g.beat || g.port.is_some())
        };
        let every = Duration::from_secs_f64(60.0 / tempo / 24.0);
        let now = Instant::now();
        if !needed {
            next = now + Duration::from_millis(200);
        } else if now >= next {
            me.tick(n);
            n += 1;
            next += every;
            // After the computer slept, it does not catch up.
            if now > next + every * 12 {
                next = now + every;
            }
        } else if next > now + every {
            next = now + every;
        }
        if looked.elapsed() > Duration::from_secs(1) {
            looked = Instant::now();
            me.rest();
        }
    }
}

/// The part that listens.
pub struct PadsFeature(pub Arc<Pads>);

impl Feature for PadsFeature {
    fn topic(&self) -> &'static str {
        "pads"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let me = Arc::clone(&self.0);
        match topic {
            "pads" => {
                self.0.page.on(from, &v);
                if flag(&v, "on") {
                    self.0.talk.rt.spawn_blocking(move || {
                        me.wake();
                        me.page.poke();
                    });
                } else {
                    self.0.job(Job::Gone(from.clone()));
                }
            }
            "pads.hit" => {
                let (hit, name) = if let Some(k) = number(&v, "key") {
                    (Hit::Key(k.clamp(0.0, 127.0) as u8), format!("k{k}"))
                } else {
                    let p = number(&v, "pad").unwrap_or(0.0).clamp(0.0, 15.0) as usize;
                    (Hit::Pad(p), format!("p{p}"))
                };
                let who = (from.clone(), name);
                self.0.job(match number(&v, "v") {
                    Some(force) if force > 0.0 => Job::Down(who, hit, force as f32),
                    _ => Job::Up(who),
                });
            }
            "pads.beat" => self.0.job(Job::Beat(flag(&v, "on"))),
            "pads.set" => self.0.job(Job::Set(v)),
            "pads.deck" => self.0.job(Job::Deck(v)),
            "pads.ports" => in_background(&self.0.talk, from, topic, v, move |_| {
                Ok(json!({ "own": me.ports.own(), "ports": me.ports.names() }))
            }),
            "pads.rec" => in_background(&self.0.talk, from, topic, v, move |v| {
                me.record(flag(v, "on"))
            }),
            "pads.songs" => in_background(&self.0.talk, from, topic, v, move |v| {
                Ok(me.find_songs(text(v, "find")))
            }),
            "pads.load" => in_background(&self.0.talk, from, topic, v, move |v| me.load(v)),
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        self.0.page.gone(who);
        self.0.job(Job::Gone(who.clone()));
    }
}

/// The real speakers and ports of this computer.
pub fn real(talk: &Talk) -> Arc<Pads> {
    let open: OpenSound =
        Box::new(|fill| music::speaker::play(fill).map(|p| Box::new(p) as Box<dyn Send>));
    Pads::new(talk, Box::new(music::midi::System), open, dirs::audio_dir())
}

#[cfg(test)]
pub mod tests;

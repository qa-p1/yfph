//! Follows the picture and the sound of one phone that watches, films what happens and tells.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use super::motion::Motion;
use super::night::Night;
use super::sound::{Heard, SoundWatch};
use crate::media::film::Film;
use crate::media::frame::{Frame, Shot};
use crate::media::framing::rotate_i420;
use crate::media::screen::shared::smaller;

/// What the person chose for this phone.
#[derive(Debug, Clone, PartialEq)]
pub struct Wish {
    pub movement: bool,
    pub sound: bool,
    /// The drawn line, from 0 to 1. Empty: the whole picture.
    pub area: Vec<(f32, f32)>,
    /// The sounds that count.
    pub hears: Vec<Heard>,
}

impl Default for Wish {
    fn default() -> Self {
        Self {
            movement: true,
            sound: true,
            area: Vec::new(),
            hears: vec![Heard::Bark, Heard::Cry, Heard::Alarm],
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// Something is happening. Told once, not again while it goes on.
    Alert(What),
    /// A film was saved.
    Filmed {
        what: String,
        kind: &'static str,
        /// When it began, in milliseconds since 1970.
        at: i64,
        secs: u32,
        path: PathBuf,
    },
    /// No picture came for a while.
    Lost,
    Back,
    Night(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Moved,
    Heard(Heard),
}

impl What {
    pub fn words(self) -> &'static str {
        match self {
            Self::Moved => "Something moved",
            Self::Heard(Heard::Alarm) => "An alarm goes off",
            Self::Heard(Heard::Glass) => "Glass broke",
            Self::Heard(Heard::Cry) => "Crying",
            Self::Heard(Heard::Bark) => "Barking",
            Self::Heard(Heard::Meow) => "Meowing",
        }
    }
}

/// How long everything takes. Tests are in a hurry.
#[derive(Debug, Clone, Copy)]
pub struct Times {
    /// A film begins so long before what happened, and ends so long after.
    pub before: Duration,
    pub after: Duration,
    pub longest: Duration,
    /// Without a picture for so long, the phone is lost.
    pub lost: Duration,
    /// The same thing is told again after so long without it.
    pub again: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            before: Duration::from_secs(5),
            after: Duration::from_secs(10),
            longest: Duration::from_secs(90),
            lost: Duration::from_secs(60),
            again: Duration::from_secs(60),
        }
    }
}

const FPS: u32 = 10;
const RATE: usize = 48_000;
/// The longer side of films and of the picture on other phones.
const SIDE: u32 = 960;

type Tell = Box<dyn Fn(News) + Send>;
type Show = Box<dyn Fn(&Frame) + Send>;

pub struct Setup {
    /// Where the models are.
    pub models: PathBuf,
    /// Gives a new film its path.
    pub path: Box<dyn Fn() -> PathBuf + Send>,
    pub tell: Tell,
    /// Gets every picture, for those who look right now.
    pub show: Show,
    pub times: Times,
}

pub struct Guard {
    wish: Arc<Mutex<Wish>>,
    video: Arc<Mutex<Option<watch::Receiver<Option<Shot>>>>>,
    sound: mpsc::Sender<Vec<f32>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Guard {
    pub fn start(setup: Setup) -> std::io::Result<Self> {
        let (sound, heard) = mpsc::channel();
        let g = Self {
            wish: Arc::default(),
            video: Arc::default(),
            sound,
            stop: Arc::default(),
        };
        let run = Run {
            wish: Arc::clone(&g.wish),
            video: Arc::clone(&g.video),
            heard,
            stop: Arc::clone(&g.stop),
            times: setup.times,
            ears: None,
            setup,
            motion: Motion::new(),
            night: Night::default(),
            dark: false,
            before: VecDeque::new(),
            sounds: VecDeque::new(),
            film: None,
            told: Vec::new(),
        };
        std::thread::Builder::new()
            .name("watch".to_owned())
            .spawn(move || run.run())?;
        Ok(g)
    }

    pub fn set(&self, wish: Wish) {
        *self.wish.lock().unwrap_or_else(|e| e.into_inner()) = wish;
    }

    /// The picture, anew each time the phone connects.
    pub fn look(&self, video: watch::Receiver<Option<Shot>>) {
        *self.video.lock().unwrap_or_else(|e| e.into_inner()) = Some(video);
    }

    /// One channel of 48 kHz.
    pub fn hear(&self, pcm: &[f32]) {
        let _ = self.sound.send(pcm.to_vec());
    }
}

struct Filming {
    film: Film,
    began: Instant,
    /// Wall clock, for the list.
    at: i64,
    until: Instant,
    moved: bool,
    /// What was heard, and how often it began.
    heard: Vec<(Heard, u32, Instant)>,
}

impl Filming {
    /// What the list calls it: sounds first, they say more.
    fn title(&self) -> (String, &'static str) {
        let Some((what, n, _)) = self.heard.iter().min_by_key(|(h, ..)| *h) else {
            return ("Moved around".to_owned(), "movement");
        };
        let word = match what {
            Heard::Alarm => return ("An alarm went off".to_owned(), "sound"),
            Heard::Glass => return ("Glass broke".to_owned(), "sound"),
            Heard::Cry => "Cried",
            Heard::Bark => "Barked",
            Heard::Meow => "Meowed",
        };
        let times = match n {
            1 => String::new(),
            2 => " twice".to_owned(),
            n => format!(" {n} times"),
        };
        (format!("{word}{times}"), "sound")
    }
}

struct Run {
    wish: Arc<Mutex<Wish>>,
    video: Arc<Mutex<Option<watch::Receiver<Option<Shot>>>>>,
    heard: mpsc::Receiver<Vec<f32>>,
    stop: Arc<AtomicBool>,
    setup: Setup,
    times: Times,
    /// Opened with the first sound.
    ears: Option<Ears>,
    motion: Motion,
    night: Night,
    dark: bool,
    /// The last seconds, in case something happens.
    before: VecDeque<(Instant, Frame)>,
    sounds: VecDeque<(Instant, Vec<f32>)>,
    film: Option<Filming>,
    told: Vec<(What, Instant)>,
}

/// Knows sounds, on a thread of its own: a slow computer must not look at fewer pictures because it listens.
struct Ears {
    pcm: mpsc::SyncSender<Vec<f32>>,
    said: mpsc::Receiver<Heard>,
}

impl Ears {
    fn open(models: &Path) -> Self {
        // About two seconds. What does not fit any more is not listened to.
        let (pcm, new) = mpsc::sync_channel::<Vec<f32>>(20);
        let (say, said) = mpsc::channel();
        let models = models.to_owned();
        let begun = std::thread::Builder::new()
            .name("yfph-ears".to_owned())
            .spawn(move || {
                let mut watch = match SoundWatch::open(&models) {
                    Ok(w) => w,
                    Err(e) => return log::warn!("no ears: {e}"),
                };
                for p in new {
                    for h in watch.feed(&p) {
                        if say.send(h).is_err() {
                            return;
                        }
                    }
                }
            });
        if let Err(e) = begun {
            log::warn!("no thread for ears: {e}");
        }
        Self { pcm, said }
    }

    fn feed(&self, pcm: &[f32]) {
        let _ = self.pcm.try_send(pcm.to_vec());
    }

    fn heard(&self) -> Vec<Heard> {
        self.said.try_iter().collect()
    }
}

impl Run {
    fn run(mut self) {
        let mut last = Instant::now();
        let mut shown: Option<Instant> = None;
        let mut lost = false;
        let mut rounds = 0u64;
        let mut n = 0u64;
        while !self.stop.load(Ordering::Relaxed) {
            let next = Instant::now() + Duration::from_secs(1) / FPS;
            rounds += 1; if rounds % 10 == 1 { let has = self.video.lock().unwrap().as_ref().map(|v| v.borrow().as_ref().map(|s| s.at.elapsed().as_millis())); eprintln!("DBG {:?} round {rounds} newest {has:?} n {n}", std::thread::current().id()); }
            let wish = self.wish.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let shot = self
                .video
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .and_then(|v| v.borrow().clone())
                .filter(|s| shown != Some(s.at));
            let now = Instant::now();
            if let Some(s) = shot {
                shown = Some(s.at);
                last = now;
                if std::mem::take(&mut lost) {
                    (self.setup.tell)(News::Back);
                    self.motion = Motion::new();
                }
                n += 1;
                self.picture(&s, &wish, n, now);
            } else if !lost && now.duration_since(last) > self.times.lost {
                lost = true;
                (self.setup.tell)(News::Lost);
            }
            self.listen(&wish);
            self.end_film(Instant::now(), false);
            if let Some(d) = next.checked_duration_since(Instant::now()) {
                std::thread::sleep(d);
            }
        }
        self.end_film(Instant::now(), true);
    }

    fn picture(&mut self, s: &Shot, wish: &Wish, n: u64, now: Instant) {
        let small = smaller(&s.frame, SIDE, None);
        let mut f = match s.rotation {
            0 => small,
            by => rotate_i420(&small, by),
        };
        // Movement is looked for before the picture is made brighter, which would move noise.
        if n.is_multiple_of(2) {
            self.motion.set_area(&wish.area);
            let e = self.motion.feed(&f);
            eprintln!("DBG {:?} pic {n} {}x{} moved {} {}", std::thread::current().id(), s.frame.width, s.frame.height, e.is_some(), self.motion.dbg);
            if e.is_some() && wish.movement {
                self.happened(What::Moved, now);
            }
        }
        let dark = self.night.see(&mut f);
        if dark != self.dark {
            self.dark = dark;
            (self.setup.tell)(News::Night(dark));
        }
        (self.setup.show)(&f);
        if let Some(r) = &mut self.film {
            let at = now.duration_since(r.began);
            if let Err(e) = r.film.push(&f, 0, at) {
                log::warn!("film: {e}");
            }
        }
        self.before.push_back((now, f));
        while self
            .before
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) > self.times.before)
        {
            self.before.pop_front();
        }
    }

    fn listen(&mut self, wish: &Wish) {
        let heard = self.ears.as_ref().map(Ears::heard).unwrap_or_default();
        for h in heard {
            if wish.sound && wish.hears.contains(&h) {
                self.happened(What::Heard(h), Instant::now());
            }
        }
        let mut pcm = Vec::new();
        while let Ok(p) = self.heard.try_recv() {
            pcm.extend(p);
            if pcm.len() > RATE * 2 {
                break;
            }
        }
        if pcm.is_empty() {
            return;
        }
        let now = Instant::now();
        if let Some(r) = &mut self.film {
            if let Err(e) = r.film.push_sound(&pcm) {
                log::warn!("sound of the film: {e}");
            }
        }
        if wish.sound {
            self.ears
                .get_or_insert_with(|| Ears::open(&self.setup.models))
                .feed(&pcm);
        }
        self.sounds.push_back((now, pcm));
        while self
            .sounds
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) > self.times.before)
        {
            self.sounds.pop_front();
        }
    }

    fn happened(&mut self, what: What, now: Instant) {
        eprintln!("DBG {:?} happened {what:?} told {:?}", std::thread::current().id(), self.told.len());
        // It goes on, or it is news.
        let before = self.told.iter_mut().find(|(w, _)| *w == what);
        let fresh = match before {
            Some((_, t)) => {
                let quiet = now.duration_since(*t) > self.times.again;
                *t = now;
                quiet
            }
            None => {
                self.told.push((what, now));
                true
            }
        };
        if self.film.is_none() {
            self.begin_film(now);
        }
        if let Some(r) = &mut self.film {
            r.until = now + self.times.after;
            match what {
                What::Moved => r.moved = true,
                What::Heard(h) => match r.heard.iter_mut().find(|(o, ..)| *o == h) {
                    // One bark sounds for two looks.
                    Some((_, n, t)) => {
                        if now.duration_since(*t) > Duration::from_millis(1_200) {
                            *n += 1;
                        }
                        *t = now;
                    }
                    None => r.heard.push((h, 1, now)),
                },
            }
        }
        if fresh {
            (self.setup.tell)(News::Alert(what));
        }
    }

    fn begin_film(&mut self, now: Instant) {
        let began = self.before.front().map_or(now, |(t, _)| *t);
        let Some(size) = self.before.back().map(|(_, f)| (f.width, f.height)) else {
            return;
        };
        let made = Film::create(&(self.setup.path)(), size, FPS).map(Film::with_sound);
        let mut film = match made {
            Ok(f) => f,
            Err(e) => {
                log::warn!("film: {e}");
                return;
            }
        };
        for (t, f) in &self.before {
            let _ = film.push(f, 0, t.duration_since(began));
        }
        // The sound begins with the first picture too.
        let kept: Vec<f32> = self
            .sounds
            .iter()
            .filter(|(t, _)| *t >= began)
            .flat_map(|(_, p)| p.iter().copied())
            .collect();
        let long = (now.duration_since(began).as_secs_f32() * RATE as f32) as usize;
        let start = kept.len().saturating_sub(long);
        if kept.len() < long {
            let _ = film.push_sound(&vec![0.0; long - kept.len()]);
        }
        let _ = film.push_sound(&kept[start..]);
        let ago = now.duration_since(began).as_millis() as i64;
        self.film = Some(Filming {
            film,
            began,
            at: chrono::Utc::now().timestamp_millis() - ago,
            until: now + self.times.after,
            moved: false,
            heard: Vec::new(),
        });
    }

    fn end_film(&mut self, now: Instant, anyway: bool) {
        let over = self
            .film
            .as_ref()
            .is_some_and(|r| now >= r.until || now.duration_since(r.began) > self.times.longest);
        if !over && !anyway {
            return;
        }
        let Some(r) = self.film.take() else { return };
        let (what, kind) = r.title();
        let long = now.duration_since(r.began);
        match r.film.finish(long) {
            Ok(Some(path)) => (self.setup.tell)(News::Filmed {
                what,
                kind,
                at: r.at,
                secs: long.as_secs_f32().round() as u32,
                path,
            }),
            Ok(None) => {}
            Err(e) => log::warn!("film: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(n: u64, pet: Option<f32>) -> Shot {
        let mut f = Frame::new_blank(320, 180, n);
        for (i, p) in f.y.iter_mut().enumerate() {
            let (x, y) = (i % 320, i / 320);
            let on = pet.is_some_and(|at| {
                let px = at * 320.0;
                (x as f32 - px).abs() < 25.0 && (80..130).contains(&y)
            });
            *p = if on {
                200
            } else {
                110 + (x / 40 % 2 * 30) as u8
            };
        }
        Shot {
            frame: Arc::new(f),
            rotation: 0,
            at: Instant::now(),
        }
    }

    fn times() -> Times {
        Times {
            before: Duration::from_millis(800),
            after: Duration::from_millis(700),
            longest: Duration::from_secs(20),
            lost: Duration::from_millis(600),
            again: Duration::from_secs(20),
        }
    }

    #[test]
    fn movement_is_told_once_and_filmed_from_before_until_after() {
        let dir = std::env::temp_dir().join(format!("yfph_guard_{}", std::process::id()));
        let (tx, rx) = mpsc::channel();
        let to = dir.clone();
        let g = Guard::start(Setup {
            models: PathBuf::from("none"),
            path: Box::new(move || to.join("a.mp4")),
            tell: Box::new(move |n| {
                let _ = tx.send(n);
            }),
            show: Box::new(|_| {}),
            times: times(),
        })
        .expect("start");
        let (video, seen) = watch::channel(None);
        g.look(seen);
        let mut n = 0;
        let mut play = |ms: u64, pet: &dyn Fn(u64) -> Option<f32>| {
            for i in 0..ms / 50 {
                n += 1;
                let _ = video.send(Some(shot(n, pet(i))));
                g.hear(&vec![0.05; 2_400]);
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        play(3_000, &|_| None);
        play(1_500, &|i| Some(0.2 + i as f32 * 0.02));
        play(6_500, &|_| None);
        let mut got: Vec<News> = rx.try_iter().collect();
        got.retain(|n| !matches!(n, News::Night(_)));
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0], News::Alert(What::Moved));
        let News::Filmed {
            what, kind, path, ..
        } = &got[1]
        else {
            panic!("{got:?}");
        };
        assert_eq!((what.as_str(), *kind), ("Moved around", "movement"));
        let pcm = crate::media::decode::load_mono(path, 30).expect("its sound");
        let secs = pcm.len() as f32 / 48_000.0;
        assert!(secs > 1.8, "from before until after: {secs}");
        // The phone went away, and came back.
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [News::Lost]);
        let _ = video.send(Some(shot(9_999, None)));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(rx.try_iter().next(), Some(News::Back));
        drop(g);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

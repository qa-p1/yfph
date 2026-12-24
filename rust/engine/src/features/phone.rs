//! Pictures and films of a phone's screen, kept on this computer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use yfph_core::model::{AppFailure, DeviceId, FailureCode, JsonMap};

use super::{failed, flag, in_background, text, Feature, Talk, Who};
use crate::media::film::Film;
use crate::media::frame::{Frame, Shot};
use crate::media::framing::rotate_i420;
use crate::media::host::MediaHost;
use crate::wall::class::rgb;

/// Where pictures and films go.
#[derive(Debug, Clone)]
pub struct Folders {
    pub pictures: PathBuf,
    pub films: PathBuf,
}

pub fn folders(talk: &Talk) -> Folders {
    let own =
        |d: Option<PathBuf>, or: &str| d.map_or_else(|| talk.dir.join(or), |d| d.join("yfph"));
    Folders {
        pictures: own(dirs::picture_dir(), "Pictures"),
        films: own(dirs::video_dir(), "Videos"),
    }
}

/// `Phone 2026-12-23 21.47.05`, which every system takes as a name.
pub fn dated(what: &str) -> String {
    format!(
        "{what} {}",
        chrono::Local::now().format("%Y-%m-%d %H.%M.%S")
    )
}

/// A path in `dir` that nothing has yet.
pub fn free(dir: &std::path::Path, name: &str, end: &str) -> PathBuf {
    let mut p = dir.join(format!("{name}.{end}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{name} {n}.{end}"));
        n += 1;
    }
    p
}

fn upright(s: &Shot) -> Frame {
    match s.rotation {
        0 => Frame::clone(&s.frame),
        by => rotate_i420(&s.frame, by),
    }
}

/// `phone.shot {phone}` and `phone.record {phone, on}`. Both answer with the path of the file.
pub struct PhoneView {
    talk: Talk,
    host: Weak<MediaHost>,
    to: Folders,
    /// The films that run, with what ends them.
    films: Arc<Mutex<HashMap<String, tokio::sync::oneshot::Sender<Done>>>>,
}

type Done = Box<dyn FnOnce(Result<Value, AppFailure>) + Send>;

fn gone() -> AppFailure {
    failed(FailureCode::NotFound, "Show the screen of the phone first.")
}

impl PhoneView {
    pub fn new(talk: &Talk, host: &Arc<MediaHost>, to: Folders) -> Self {
        Self {
            talk: talk.clone(),
            host: Arc::downgrade(host),
            to,
            films: Arc::default(),
        }
    }

    fn record(&self, phone: &str) -> Result<Value, AppFailure> {
        let host = self.host.upgrade().ok_or_else(gone)?;
        let mut video = host.phone_screen(&DeviceId::from(phone)).ok_or_else(gone)?;
        let (stop, mut stopped) = tokio::sync::oneshot::channel::<Done>();
        self.films
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(phone.to_owned(), stop);
        let (films, id, dir) = (
            Arc::clone(&self.films),
            phone.to_owned(),
            self.to.films.clone(),
        );
        self.talk.rt.spawn(async move {
            let began = Instant::now();
            let mut film: Option<(Film, bool)> = None;
            let mut made: Vec<PathBuf> = Vec::new();
            let mut last: Option<Shot> = None;
            let done = loop {
                tokio::select! {
                    d = &mut stopped => break d.ok(),
                    r = video.changed() => if r.is_err() { break None },
                    // A still screen sends nothing, but time goes on.
                    () = tokio::time::sleep(Duration::from_millis(500)) => {}
                }
                let shot = video.borrow_and_update().clone().or(last);
                let Some(s) = shot else {
                    last = None;
                    continue;
                };
                let at = began.elapsed();
                let (dir, old) = (dir.clone(), film.take());
                last = Some(s.clone());
                let step = tokio::task::spawn_blocking(move || {
                    let turned = s.rotation % 180 != 0;
                    let wide = (s.frame.width > s.frame.height) != turned;
                    let mut before = None;
                    let mut film = match old {
                        Some((f, w)) if w == wide => f,
                        other => {
                            // The phone was turned. A film has one shape, so the next one starts.
                            before = other.and_then(|(f, _)| f.finish(at).ok().flatten());
                            let (w, h) = if turned {
                                (s.frame.height, s.frame.width)
                            } else {
                                (s.frame.width, s.frame.height)
                            };
                            let path = free(&dir, &dated("Phone"), "mp4");
                            Film::create(&path, (w, h), 30).ok()?
                        }
                    };
                    if let Err(e) = film.push(&s.frame, s.rotation, at) {
                        log::warn!("film: {e}");
                    }
                    Some((film, wide, before))
                });
                if let Ok(Some((f, wide, before))) = step.await {
                    film = Some((f, wide));
                    made.extend(before);
                }
            };
            films.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
            let at = began.elapsed();
            let end = tokio::task::spawn_blocking(move || {
                film.and_then(|(f, _)| f.finish(at).ok().flatten())
            });
            made.extend(end.await.ok().flatten());
            if let Some(tell) = done {
                tell(match made.last() {
                    Some(p) => Ok(json!({ "path": p.display().to_string(), "files": made.len() })),
                    None => Err(failed(FailureCode::NotFound, "Nothing was recorded.")),
                });
            }
        });
        Ok(json!({ "on": true }))
    }
}

impl Feature for PhoneView {
    fn topic(&self) -> &'static str {
        "phone"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let phone = text(&v, "phone").to_owned();
        match topic {
            "phone.shot" => {
                let (host, dir) = (self.host.clone(), self.to.pictures.clone());
                in_background(&self.talk, from, topic, v, move |_| {
                    let video = host
                        .upgrade()
                        .and_then(|h| h.phone_screen(&DeviceId::from(phone.as_str())));
                    let shot = video.and_then(|v| v.borrow().clone()).ok_or_else(gone)?;
                    let f = upright(&shot);
                    let path = free(&dir, &dated("Phone"), "png");
                    let save = || {
                        std::fs::create_dir_all(&dir).ok()?;
                        let px = image::RgbImage::from_raw(f.width, f.height, rgb(&f)?)?;
                        px.save(&path).ok()
                    };
                    save().ok_or_else(|| {
                        failed(FailureCode::NotSupported, "The picture could not be saved.")
                    })?;
                    Ok(json!({ "path": path.display().to_string() }))
                });
            }
            "phone.record" => {
                let running = self
                    .films
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&phone);
                match (flag(&v, "on"), running) {
                    (true, None) => {
                        let got = self.record(&phone);
                        self.talk.answer(from, topic, &v, got);
                    }
                    (true, Some(stop)) => {
                        self.films
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(phone, stop);
                        self.talk.answer(from, topic, &v, Ok(json!({ "on": true })));
                    }
                    (false, Some(stop)) => {
                        let (talk, from, topic) =
                            (self.talk.clone(), from.clone(), topic.to_owned());
                        let _ = stop.send(Box::new(move |got| talk.answer(&from, &topic, &v, got)));
                    }
                    (false, None) => self.talk.answer(from, topic, &v, Err(gone())),
                }
            }
            _ => {}
        }
    }
}

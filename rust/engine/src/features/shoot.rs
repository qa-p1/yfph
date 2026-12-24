//! Photos that a phone takes: single ones, and those that become a film.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde_json::{json, Value};

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::phone::{dated, free, Folders};
use super::{failed, files, flag, in_background, number, text, Feature, Talk, Who};
use crate::media::frame::Frame;
use crate::media::timelapse;
use crate::vision::gesture::{shown, Gesture};
use crate::vision::hand::Hands;

/// Told to everyone who may press the button of a phone: its name, while it waits for that.
#[derive(Default)]
struct Ready {
    phones: HashMap<Who, String>,
    /// Pages that show them.
    who: HashSet<Who>,
}

/// - `shoot.frame {film, n, file}` keeps one photo of a film.
/// - `shoot.film {film, order, fps, name, keep}` makes the film, tells `shoot.step {film, done}`
///   meanwhile and answers `{path, name, secs}`.
/// - `shoot.drop {film}` throws the photos away.
/// - `shoot.photo {file}` keeps a single photo, `shoot.open {path}` opens what was made.
/// - `shoot.hand {grey, w, h}` answers whether an open hand is held up.
/// - `shoot.ready {on, name}` says that a phone waits for its button, `shoot {on}` lists such
///   phones, and `shoot.now {phone}` presses it.
pub struct Shoot {
    talk: Talk,
    to: Folders,
    models: PathBuf,
    made: Arc<Mutex<HashSet<String>>>,
    hands: Arc<Mutex<Option<Hands>>>,
    ready: Mutex<Ready>,
}

impl Shoot {
    pub fn new(talk: &Talk, to: Folders, models: PathBuf) -> Self {
        // Photos of films that were never finished.
        let _ = std::fs::remove_dir_all(talk.dir.join("shoot"));
        Self {
            talk: talk.clone(),
            to,
            models,
            made: Arc::default(),
            hands: Arc::default(),
            ready: Mutex::default(),
        }
    }

    fn tell_ready(&self) {
        let (who, list) = {
            let g = self.ready.lock().unwrap_or_else(|e| e.into_inner());
            let list: Vec<Value> = g
                .phones
                .iter()
                .map(|(id, name)| json!({ "id": id, "name": name }))
                .collect();
            (g.who.clone(), list)
        };
        for w in who {
            self.talk.tell(&w, "shoot", json!({ "phones": list }));
        }
    }
}

fn io(e: std::io::Error) -> AppFailure {
    failed(FailureCode::NotFound, format!("Not saved: {e}"))
}

struct Work {
    talk: Talk,
    from: Who,
    to: Folders,
    models: PathBuf,
    made: Arc<Mutex<HashSet<String>>>,
    hands: Arc<Mutex<Option<Hands>>>,
}

impl Work {
    /// The photos of one film, out of the way of other phones.
    fn dir(&self, v: &JsonMap) -> PathBuf {
        let of = |s: &str| files::safe_name(s);
        self.talk
            .dir
            .join("shoot")
            .join(format!("{} {}", of(&self.from), of(text(v, "film"))))
    }

    fn remember(&self, path: &std::path::Path) -> String {
        let p = path.to_string_lossy().into_owned();
        let mut g = self.made.lock().unwrap_or_else(|e| e.into_inner());
        g.insert(p.clone());
        p
    }

    fn film(&self, v: &JsonMap) -> Result<Value, AppFailure> {
        let dir = self.dir(v);
        let photos: Vec<PathBuf> = v
            .get("order")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(|n| dir.join(format!("{n:06}.jpg")))
            .filter(|p| p.is_file())
            .collect();
        let what = if text(v, "name").is_empty() {
            "Film"
        } else {
            text(v, "name")
        };
        let name = dated(&files::safe_name(what));
        let out = free(&self.to.films, &name, "mp4");
        let fps = number(v, "fps").unwrap_or(12.0) as u32;
        let mut told = 0;
        let made = timelapse::make(&photos, &out, fps, |n| {
            let done = n * 100 / photos.len().max(1);
            if done > told {
                told = done;
                let film = text(v, "film");
                self.talk.tell(
                    &self.from,
                    "shoot.step",
                    json!({ "film": film, "done": done }),
                );
            }
            true
        });
        let secs = match made {
            Ok(Some(d)) => d.as_secs_f64(),
            Ok(None) => return Err(failed(FailureCode::NotFound, "There are no photos yet.")),
            Err(e) => {
                let _ = std::fs::remove_file(&out);
                let why = format!("The film could not be made: {e}");
                return Err(failed(FailureCode::NotSupported, why));
            }
        };
        if flag(v, "keep") {
            let kept = self.to.pictures.join(format!("{name} photos"));
            std::fs::create_dir_all(&kept).map_err(io)?;
            for (i, p) in photos.iter().enumerate() {
                std::fs::copy(p, kept.join(format!("{:04}.jpg", i + 1))).map_err(io)?;
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        Ok(json!({
            "path": self.remember(&out),
            "name": out.file_name().map(|n| n.to_string_lossy()),
            "secs": secs,
        }))
    }

    fn hand(&self, v: &JsonMap) -> Result<Value, AppFailure> {
        let bad = || failed(FailureCode::NotSupported, "That picture could not be read.");
        let grey = base64::engine::general_purpose::STANDARD
            .decode(text(v, "grey"))
            .map_err(|_| bad())?;
        let (w, h) = (number(v, "w").unwrap_or(0.0), number(v, "h").unwrap_or(0.0));
        let (w, h) = (w as u32, h as u32);
        if w < 32 || h < 32 || w > 1_280 || h > 1_280 || grey.len() != (w * h) as usize {
            return Err(bad());
        }
        let mut f = Frame::new_blank(w, h, 0);
        f.y = grey;
        let mut g = self.hands.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            let open = Hands::open(&self.models).map_err(|e| {
                log::warn!("hands: {e}");
                failed(
                    FailureCode::NotSupported,
                    "Hands cannot be seen on this computer.",
                )
            })?;
            *g = Some(open);
        }
        let up = g.as_mut().is_some_and(|h| {
            h.read(&f, 2)
                .iter()
                .any(|h| shown(h) == Some(Gesture::Open))
        });
        Ok(json!({ "up": up }))
    }

    fn run(&self, topic: &str, v: &JsonMap) -> Result<Value, AppFailure> {
        match topic {
            "shoot.frame" => {
                let n = number(v, "n").unwrap_or(0.0) as u64;
                let name = format!("{n:06}.jpg");
                let dir = self.dir(v);
                let _ = std::fs::remove_file(dir.join(&name));
                files::take(&self.talk, text(v, "file"), &dir, &name)?;
                Ok(Value::Null)
            }
            "shoot.film" => self.film(v),
            "shoot.drop" => {
                let _ = std::fs::remove_dir_all(self.dir(v));
                Ok(Value::Null)
            }
            "shoot.photo" => {
                let dir = &self.to.pictures;
                let name = free(dir, &dated("Photo"), "jpg");
                let name = name.file_name().unwrap_or_default().to_string_lossy();
                let at = files::take(&self.talk, text(v, "file"), dir, &name)?;
                Ok(json!({ "path": self.remember(&at), "name": name }))
            }
            "shoot.open" => {
                let path = text(v, "path");
                let mine = {
                    let g = self.made.lock().unwrap_or_else(|e| e.into_inner());
                    g.contains(path)
                };
                if !mine {
                    return Err(failed(FailureCode::NotFound, "That is not there any more."));
                }
                crate::apps::system::open(path)
                    .map_err(|e| failed(FailureCode::NotSupported, e))?;
                Ok(Value::Null)
            }
            _ => self.hand(v),
        }
    }
}

impl Feature for Shoot {
    fn topic(&self) -> &'static str {
        "shoot"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let lock = || self.ready.lock().unwrap_or_else(|e| e.into_inner());
        match topic {
            "shoot" => {
                if flag(&v, "on") {
                    lock().who.insert(from.clone());
                } else {
                    lock().who.remove(from);
                }
                self.tell_ready();
            }
            "shoot.ready" => {
                if flag(&v, "on") {
                    lock()
                        .phones
                        .insert(from.clone(), text(&v, "name").to_owned());
                } else {
                    lock().phones.remove(from);
                }
                self.tell_ready();
            }
            "shoot.now" => {
                let to = text(&v, "phone").to_owned();
                let there = lock().phones.contains_key(&to);
                if there {
                    self.talk.tell(&to, "shoot.now", json!({}));
                }
                let got = if there {
                    Ok(Value::Null)
                } else {
                    let why = "Open Shoot and then Remote on that phone.";
                    Err(failed(FailureCode::NotFound, why))
                };
                self.talk.answer(from, topic, &v, got);
            }
            "shoot.frame" | "shoot.film" | "shoot.drop" | "shoot.photo" | "shoot.open"
            | "shoot.hand" => {
                let w = Work {
                    talk: self.talk.clone(),
                    from: from.clone(),
                    to: self.to.clone(),
                    models: self.models.clone(),
                    made: Arc::clone(&self.made),
                    hands: Arc::clone(&self.hands),
                };
                let what = topic.to_owned();
                in_background(&self.talk, from, topic, v, move |v| w.run(&what, v));
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        let mut g = self.ready.lock().unwrap_or_else(|e| e.into_inner());
        g.who.remove(who);
        let was = g.phones.remove(who).is_some();
        drop(g);
        if was {
            self.tell_ready();
        }
    }
}

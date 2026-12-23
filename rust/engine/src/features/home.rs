//! For a phone that stands on a shelf: photos of this computer, and what is next in the calendar.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use rand::seq::SliceRandom;
use serde_json::{json, Value};

use yfph_core::model::{FailureCode, JsonMap};

use super::watch::Watched;
use super::{failed, in_background, number, text, Feature, Talk, Who};
use crate::agenda::{self, Event};

const MOST_PHOTOS: usize = 20_000;
/// Pictures smaller than this are icons, not photos.
const LEAST_BYTES: u64 = 60 * 1024;

#[derive(Default)]
struct Pile {
    left: Vec<PathBuf>,
    looked: Option<Instant>,
}

/// `photos.next {w, h}` answers with one photo, as large as asked. No photo comes twice before all
/// others were there.
pub struct Photos {
    talk: Talk,
    dir: Option<PathBuf>,
    pile: Arc<Mutex<Pile>>,
}

impl Photos {
    pub fn new(talk: &Talk, dir: Option<PathBuf>) -> Self {
        Self {
            talk: talk.clone(),
            dir,
            pile: Arc::default(),
        }
    }
}

fn collect(dir: &Path, deep: usize, to: &mut Vec<PathBuf>) {
    let Ok(all) = std::fs::read_dir(dir) else {
        return;
    };
    for e in all.flatten() {
        if to.len() >= MOST_PHOTOS {
            return;
        }
        let (name, path) = (e.file_name().to_string_lossy().to_lowercase(), e.path());
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            // Pictures of the screen are no photos.
            if deep > 0 && !name.starts_with('.') && !name.contains("screenshot") {
                collect(&path, deep - 1, to);
            }
        } else if [".jpg", ".jpeg", ".png"].iter().any(|x| name.ends_with(x))
            && !name.contains("screenshot")
            && e.metadata().is_ok_and(|m| m.len() >= LEAST_BYTES)
        {
            to.push(path);
        }
    }
}

/// A photo upright and small enough for the phone.
pub fn shrink(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    let mut reader = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(700 * 1024 * 1024);
    reader.limits(limits);
    let mut dec = reader.into_decoder().ok()?;
    let turn = dec.orientation().ok();
    let img = image::DynamicImage::from_decoder(dec).ok()?;
    let side = w.max(h);
    let mut img = if img.width().max(img.height()) > side {
        img.thumbnail(side, side)
    } else {
        img
    };
    if let Some(t) = turn {
        img.apply_orientation(t);
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 84)
        .encode_image(&img.into_rgb8())
        .ok()?;
    Some(out)
}

impl Feature for Photos {
    fn topic(&self) -> &'static str {
        "photos"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        if topic != "photos.next" {
            return;
        }
        let (dir, pile) = (self.dir.clone(), Arc::clone(&self.pile));
        in_background(&self.talk, from, topic, v, move |v| {
            let none = || {
                failed(
                    FailureCode::NotFound,
                    "There are no photos in Pictures yet.",
                )
            };
            let dir = dir.ok_or_else(none)?;
            let side = |k| (number(v, k).unwrap_or(1_600.0) as u32).clamp(320, 2_560);
            for _ in 0..12 {
                let path = {
                    let mut g = pile.lock().unwrap_or_else(|e| e.into_inner());
                    if g.left.is_empty() {
                        // An empty folder is not searched again and again.
                        let soon = Duration::from_secs(5);
                        if g.looked.is_some_and(|t| t.elapsed() < soon) {
                            return Err(none());
                        }
                        collect(&dir, 5, &mut g.left);
                        g.left.shuffle(&mut rand::thread_rng());
                        g.looked = Some(Instant::now());
                    }
                    g.left.pop().ok_or_else(none)?
                };
                // Broken files are passed over.
                if let Some(jpg) = shrink(&path, side("w"), side("h")) {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(jpg);
                    return Ok(json!({ "jpg": b64 }));
                }
            }
            Err(none())
        });
    }
}

const AGENDA_FILE: &str = "agenda.json";

/// The calendar as it was read last, and when.
type Known = Arc<Mutex<Option<(Instant, Vec<Event>)>>>;

/// `agenda` tells the next event of the person's calendar. `agenda.set {link}` chooses it: the
/// address of a calendar, or a file on this computer. An empty one takes it away.
pub struct Agenda {
    talk: Talk,
    told: Arc<Watched>,
    link: Arc<Mutex<String>>,
    /// Events of the last time it was read.
    known: Known,
}

fn next(events: &[Event]) -> Value {
    let now = chrono::Utc::now();
    let next = agenda::next(events, now);
    json!({
        "set": true,
        "title": next.as_ref().map(|(e, _)| e.title.as_str()),
        "place": next.as_ref().map(|(e, _)| e.place.as_str()),
        "all_day": next.as_ref().is_some_and(|(e, _)| e.all_day),
        "at": next.as_ref().map(|(_, at)| at.timestamp_millis()),
    })
}

impl Agenda {
    pub fn new(talk: &Talk) -> Self {
        let file = talk.dir.join(AGENDA_FILE);
        let link = std::fs::read(file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let link: Arc<Mutex<String>> = Arc::new(Mutex::new(link));
        let known: Known = Arc::default();
        let (l, k) = (Arc::clone(&link), Arc::clone(&known));
        let told = Watched::new(talk, "agenda", Duration::from_secs(60), move || {
            let link = l.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if link.is_empty() {
                return json!({ "set": false });
            }
            let mut g = k.lock().unwrap_or_else(|e| e.into_inner());
            let old = g
                .as_ref()
                .is_none_or(|(t, _)| t.elapsed() > Duration::from_secs(900));
            if old {
                match agenda::read(&link) {
                    Ok(e) => *g = Some((Instant::now(), e)),
                    // Without a network the last events still count.
                    Err(e) => log::warn!("calendar: {e}"),
                }
            }
            match &*g {
                Some((_, e)) => next(e),
                None => json!({ "set": true }),
            }
        });
        Self {
            talk: talk.clone(),
            told,
            link,
            known,
        }
    }
}

impl Feature for Agenda {
    fn topic(&self) -> &'static str {
        "agenda"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        match topic {
            "agenda" => self.told.on(from, &v),
            "agenda.set" => {
                let (link, known) = (Arc::clone(&self.link), Arc::clone(&self.known));
                let (told, file) = (Arc::clone(&self.told), self.talk.dir.join(AGENDA_FILE));
                in_background(&self.talk, from, topic, v, move |v| {
                    let new = text(v, "link").trim().to_owned();
                    let mut events = None;
                    if !new.is_empty() {
                        let got =
                            agenda::read(&new).map_err(|e| failed(FailureCode::NotFound, e))?;
                        events = Some((Instant::now(), got));
                    }
                    let _ = std::fs::write(file, json!(new).to_string());
                    *link.lock().unwrap_or_else(|e| e.into_inner()) = new;
                    *known.lock().unwrap_or_else(|e| e.into_inner()) = events;
                    told.poke();
                    Ok(Value::Null)
                });
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        self.told.gone(who);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_are_collected_without_icons_and_pictures_of_the_screen() {
        let dir = std::env::temp_dir().join(format!("yfph-photos-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Trip/Screenshots")).unwrap();
        let noise: Vec<u8> = (0..400u32 * 300 * 3)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        let img = image::RgbImage::from_raw(400, 300, noise).unwrap();
        img.save(dir.join("Trip/beach.JPG")).unwrap();
        img.save(dir.join("Trip/Screenshots/a.png")).unwrap();
        std::fs::write(dir.join("icon.png"), [0; 100]).unwrap();
        let mut got = Vec::new();
        collect(&dir, 5, &mut got);
        assert_eq!(got, [dir.join("Trip/beach.JPG")]);
        let small = shrink(&got[0], 320, 200).unwrap();
        let small = image::load_from_memory(&small).unwrap();
        assert_eq!((small.width(), small.height()), (320, 240));
        let _ = std::fs::remove_dir_all(dir);
    }
}

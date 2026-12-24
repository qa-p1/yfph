//! The finished camera pictures on a phone's page, and own backgrounds.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, Weak};

use base64::Engine;
use serde_json::{json, Value};
use tokio::sync::broadcast;

use yfph_core::model::{DeviceId, FailureCode, JsonMap};

use super::{failed, files, flag, in_background, text, Feature, Talk, Who};
use crate::media::host::MediaHost;
use crate::session::PreviewFrame;

/// `look {on, ids}` sends small pictures of those cameras; without `ids` it is the asker's own.
pub struct Look {
    talk: Talk,
    host: Weak<MediaHost>,
    who: Mutex<HashMap<Who, HashSet<DeviceId>>>,
}

fn jpeg(f: &PreviewFrame) -> Option<Vec<u8>> {
    let (w, h) = (u32::from(f.width), u32::from(f.height));
    let img = image::RgbaImage::from_raw(w, h, f.rgba.clone())?;
    let small = if w > 480 {
        image::imageops::thumbnail(&img, 480, (480 * h / w).max(1))
    } else {
        img
    };
    let rgb = image::DynamicImage::ImageRgba8(small).into_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 70)
        .encode_image(&rgb)
        .ok()?;
    Some(out)
}

impl Look {
    pub fn new(
        talk: &Talk,
        host: &Arc<MediaHost>,
        mut frames: broadcast::Receiver<PreviewFrame>,
    ) -> Arc<Self> {
        let me = Arc::new(Self {
            talk: talk.clone(),
            host: Arc::downgrade(host),
            who: Mutex::new(HashMap::new()),
        });
        let weak = Arc::downgrade(&me);
        talk.rt.spawn(async move {
            loop {
                let f = match frames.recv().await {
                    Ok(f) => f,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return,
                };
                let Some(me) = weak.upgrade() else { return };
                let to: Vec<Who> = me
                    .lock()
                    .iter()
                    .filter(|(_, ids)| ids.contains(&f.device_id))
                    .map(|(w, _)| w.clone())
                    .collect();
                if to.is_empty() {
                    continue;
                }
                let (id, w, h) = (f.device_id.clone(), f.width, f.height);
                let Ok(Some(pic)) = tokio::task::spawn_blocking(move || jpeg(&f)).await else {
                    continue;
                };
                let b64 = base64::engine::general_purpose::STANDARD.encode(pic);
                for who in to {
                    me.talk.tell(
                        &who,
                        "look",
                        json!({ "id": id, "jpg": b64, "w": w, "h": h }),
                    );
                }
            }
        });
        me
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Who, HashSet<DeviceId>>> {
        self.who.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn watch(&self, who: &Who, ids: HashSet<DeviceId>) {
        if let Some(h) = self.host.upgrade() {
            h.watch_previews(&format!("look {who}"), ids.clone());
        }
        let mut g = self.lock();
        if ids.is_empty() {
            g.remove(who);
        } else {
            g.insert(who.clone(), ids);
        }
    }
}

impl Feature for Look {
    fn topic(&self) -> &'static str {
        "look"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        match topic {
            "look" => {
                let ids = match v.get("ids").and_then(Value::as_array) {
                    _ if !flag(&v, "on") => HashSet::new(),
                    Some(l) => l
                        .iter()
                        .filter_map(|i| i.as_str().map(DeviceId::from))
                        .collect(),
                    None => HashSet::from([from.clone()]),
                };
                self.watch(from, ids);
            }
            "look.photo" => {
                let talk = self.talk.clone();
                in_background(&self.talk, from, topic, v, move |v| {
                    let dir = talk.dir.join("backgrounds");
                    let at = files::take(&talk, text(v, "upload"), &dir, text(v, "name"))?;
                    if image::ImageReader::open(&at)
                        .ok()
                        .and_then(|r| r.with_guessed_format().ok()?.decode().ok())
                        .is_none()
                    {
                        let _ = std::fs::remove_file(&at);
                        return Err(failed(
                            FailureCode::NotSupported,
                            "That picture could not be read. Use a JPG or PNG.",
                        ));
                    }
                    let name = at.file_name().unwrap_or_default().to_string_lossy();
                    Ok(json!({ "background": name }))
                });
            }
            _ => {}
        }
    }

    fn on_gone(&self, who: &Who) {
        self.watch(who, HashSet::new());
    }
}

/// Which camera the others see: `director {active, pip, auto_cut, fade}`, any of them.
/// What all cameras share.
const DIRECTED: [&str; 6] = [
    "active",
    "pip",
    "auto_cut",
    "fade",
    "with_screen",
    "screen_source",
];

pub struct Director {
    talk: Talk,
    host: Weak<MediaHost>,
}

impl Director {
    pub fn new(talk: &Talk, host: &Arc<MediaHost>) -> Self {
        Self {
            talk: talk.clone(),
            host: Arc::downgrade(host),
        }
    }
}

impl Feature for Director {
    fn topic(&self) -> &'static str {
        "director"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let mut patch = v.clone();
        patch.retain(|k, _| DIRECTED.contains(&k.as_str()));
        if let Some(h) = self.host.upgrade() {
            h.direct(&patch);
        }
        self.talk.answer(from, topic, &v, Ok(Value::Null));
    }
}

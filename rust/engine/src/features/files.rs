//! Files on their way from a phone or from the window: own sounds, pictures, scans.
//!
//! They come in parts: `file.part {id, at, b64}`. Another feature then takes the file by
//! its id.

use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use serde_json::{json, Value};

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::{failed, in_background, number, text, Feature, Talk, Who};

const MAX: u64 = 4 * 1024 * 1024 * 1024;

pub struct Files {
    talk: Talk,
    names: Mutex<HashMap<String, String>>,
}

/// Letters, digits, dots, dashes and spaces only, so that a name never leaves its folder.
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '(' | ')') {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    let s = s.trim_matches(['.', ' ']).to_owned();
    if s.is_empty() {
        "file".to_owned()
    } else {
        s
    }
}

/// A path in `dir` that does not exist yet: `Scan.pdf`, `Scan 2.pdf`.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let name = safe_name(name);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_owned(), format!(".{e}")),
        None => (name, String::new()),
    };
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}{ext}")),
            _ => dir.join(format!("{stem} {n}{ext}")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join("file"))
}

fn waiting(talk: &Talk, id: &str) -> PathBuf {
    talk.dir.join("incoming").join(safe_name(id))
}

/// Moves a file that arrived to where it belongs, and gives back where that is.
pub fn take(talk: &Talk, id: &str, dir: &Path, name: &str) -> Result<PathBuf, AppFailure> {
    let io = |e: std::io::Error| failed(FailureCode::NotFound, format!("Not saved: {e}"));
    let from = waiting(talk, id);
    std::fs::create_dir_all(dir).map_err(io)?;
    let to = free_path(dir, name);
    // A rename does not work between two disks.
    if std::fs::rename(&from, &to).is_err() {
        std::fs::copy(&from, &to).map_err(io)?;
        let _ = std::fs::remove_file(&from);
    }
    Ok(to)
}

impl Files {
    pub fn new(talk: &Talk) -> Self {
        // What was left over when the app closed.
        let _ = std::fs::remove_dir_all(talk.dir.join("incoming"));
        Self {
            talk: talk.clone(),
            names: Mutex::new(HashMap::new()),
        }
    }
}

impl Feature for Files {
    fn topic(&self) -> &'static str {
        "file"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        if topic != "file.part" {
            return;
        }
        let path = waiting(&self.talk, text(&v, "id"));
        self.names
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(text(&v, "id").to_owned(), from.clone());
        // Each part says where it belongs, because several are on their way at once.
        in_background(&self.talk, from, topic, v, move |v| {
            let io = |e: std::io::Error| failed(FailureCode::NotFound, format!("Not saved: {e}"));
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(text(v, "b64"))
                .map_err(|_| failed(FailureCode::NotFound, "That file arrived broken."))?;
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(io)?;
            }
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(false)
                .open(&path)
                .map_err(io)?;
            let at = number(v, "at").unwrap_or(0.0).max(0.0) as u64;
            if at > MAX {
                return Err(failed(FailureCode::Refused, "That file is too big."));
            }
            f.seek(SeekFrom::Start(at)).map_err(io)?;
            f.write_all(&bytes).map_err(io)?;
            let size = f.metadata().map_err(io)?.len();
            if size > MAX {
                let _ = std::fs::remove_file(&path);
                return Err(failed(FailureCode::Refused, "That file is too big."));
            }
            Ok(json!({ "size": size }))
        });
    }

    fn on_gone(&self, who: &Who) {
        let mut g = self.names.lock().unwrap_or_else(|e| e.into_inner());
        g.retain(|id, from| {
            if from != who {
                return true;
            }
            let _ = std::fs::remove_file(waiting(&self.talk, id));
            false
        });
    }
}

/// A file as parts that fit in messages, for [`send`].
pub fn send(talk: &Talk, to: &Who, topic: &str, id: &str, bytes: &[u8]) {
    let mut parts = bytes.chunks(48 * 1024).peekable();
    let mut first = true;
    while let Some(p) = parts.next() {
        let b64 = base64::engine::general_purpose::STANDARD.encode(p);
        let last = parts.peek().is_none();
        let v: Value = json!({ "id": id, "first": first, "last": last, "b64": b64 });
        talk.tell(to, topic, v);
        first = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::pads::tests::talk;
    use yfph_core::model::CoreEvent;

    #[tokio::test(flavor = "multi_thread")]
    async fn parts_may_overtake_each_other() {
        let (talk, mut events, dir) = talk("files").await;
        let f = Files::new(&talk);
        let whole: Vec<u8> = (0..1_000u32).map(|i| i as u8).collect();
        for at in [500usize, 0, 750, 250] {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&whole[at..at + 250]);
            let v = json!({ "id": "up1", "at": at, "b64": b64, "q": at });
            f.on_tell(&Who::default(), "file.part", v.as_object().unwrap().clone());
        }
        let mut done = 0;
        while done < 4 {
            if let CoreEvent::Told { v, .. } = events.recv().await.unwrap() {
                assert!(v.get("error").is_none());
                done += 1;
            }
        }
        let to = take(&talk, "up1", &dir.join("here"), "a.bin").unwrap();
        assert_eq!(std::fs::read(to).unwrap(), whole);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn names_stay_in_their_folder() {
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name("Müll 1.png"), "Müll 1.png");
        assert_eq!(safe_name("..."), "file");
        assert_eq!(safe_name("a\\b:c"), "a_b_c");
    }
}

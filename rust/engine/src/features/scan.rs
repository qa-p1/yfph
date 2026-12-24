//! Pages that a phone scanned, kept on this computer, and what a code led to.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use super::phone::{dated, free};
use super::{failed, files, in_background, text, Feature, Talk, Who};

/// Opens a file or an address with the app the person uses for it.
pub type Open = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// `scan.save {file}` answers `{path, name, folder}`. `scan.open {path}` opens one of those, and
/// `scan.link {url}` a website.
pub struct Scans {
    talk: Talk,
    dir: PathBuf,
    open: Open,
    saved: Arc<Mutex<HashSet<String>>>,
}

pub fn folder(talk: &Talk) -> PathBuf {
    dirs::document_dir().map_or_else(|| talk.dir.join("Scans"), |d| d.join("yfph"))
}

impl Scans {
    pub fn new(talk: &Talk, dir: PathBuf, open: Open) -> Self {
        Self {
            talk: talk.clone(),
            dir,
            open,
            saved: Arc::default(),
        }
    }
}

fn save(talk: &Talk, dir: &std::path::Path, v: &JsonMap) -> Result<PathBuf, AppFailure> {
    let at = free(dir, &dated("Scan"), "pdf");
    let name = at.file_name().unwrap_or_default().to_string_lossy();
    files::take(talk, text(v, "file"), dir, &name)
}

impl Feature for Scans {
    fn topic(&self) -> &'static str {
        "scan"
    }

    fn on_tell(&self, from: &Who, topic: &str, v: JsonMap) {
        let (talk, dir) = (self.talk.clone(), self.dir.clone());
        let (open, saved) = (Arc::clone(&self.open), Arc::clone(&self.saved));
        let what = topic.to_owned();
        in_background(&self.talk, from, topic, v, move |v| {
            let mine = |path: &str, add: bool| {
                let mut g = saved.lock().unwrap_or_else(|e| e.into_inner());
                if add {
                    g.insert(path.to_owned())
                } else {
                    g.contains(path)
                }
            };
            let could_not = |why: String| failed(FailureCode::NotSupported, why);
            match what.as_str() {
                "scan.save" => {
                    let at = save(&talk, &dir, v)?;
                    let path = at.to_string_lossy().into_owned();
                    mine(&path, true);
                    Ok(json!({
                        "path": path,
                        "name": at.file_name().map(|n| n.to_string_lossy()),
                        "folder": dir.file_name().map(|n| n.to_string_lossy()),
                    }))
                }
                // A phone can only open what it brought.
                "scan.open" if mine(text(v, "path"), false) => {
                    open(text(v, "path")).map_err(could_not)?;
                    Ok(Value::Null)
                }
                "scan.link" => {
                    let url = text(v, "url");
                    let low = url.to_ascii_lowercase();
                    if !low.starts_with("https://") && !low.starts_with("http://") {
                        return Err(failed(FailureCode::Refused, "That is not a website."));
                    }
                    open(url).map_err(could_not)?;
                    Ok(Value::Null)
                }
                _ => Err(failed(
                    FailureCode::NotFound,
                    "That scan is not here any more.",
                )),
            }
        });
    }
}

//! The films of a night, and what is thrown away when they need too much room.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Oldest films go when all together need more.
pub const MOST_BYTES: u64 = 5 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    /// The name of the phone that watched.
    pub name: String,
    /// `Moved around`, `Barked twice`.
    pub what: String,
    /// `sound` or `movement`.
    pub kind: String,
    /// Milliseconds since 1970.
    pub at: i64,
    pub secs: u32,
    pub path: PathBuf,
    pub bytes: u64,
}

pub struct Clips {
    list: PathBuf,
    all: Vec<Clip>,
    most: u64,
}

impl Clips {
    /// `list` is the file that remembers what the films show.
    pub fn open(list: PathBuf, most: u64) -> Self {
        let mut all: Vec<Clip> = std::fs::read(&list)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // The person may have deleted or moved some.
        all.retain(|c| c.path.is_file());
        Self { list, all, most }
    }

    /// Newest first.
    pub fn newest(&self, most: usize) -> Vec<Clip> {
        self.all.iter().rev().take(most).cloned().collect()
    }

    pub fn get(&self, id: &str) -> Option<&Clip> {
        self.all.iter().find(|c| c.id == id)
    }

    fn save(&self) {
        let put = || -> std::io::Result<()> {
            let new = self.list.with_extension("new");
            std::fs::write(&new, serde_json::to_vec(&self.all)?)?;
            std::fs::rename(&new, &self.list)
        };
        if let Err(e) = put() {
            log::warn!("list of films: {e}");
        }
    }

    pub fn add(&mut self, c: Clip) {
        self.all.push(c);
        let mut sum: u64 = self.all.iter().map(|c| c.bytes).sum();
        while sum > self.most && self.all.len() > 1 {
            let old = self.all.remove(0);
            sum -= old.bytes;
            remove(&old.path);
        }
        self.save();
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let Some(i) = self.all.iter().position(|c| c.id == id) else {
            return false;
        };
        remove(&self.all.remove(i).path);
        self.save();
        true
    }
}

fn remove(path: &Path) {
    if let Err(e) = std::fs::remove_file(path) {
        log::warn!("an old film stays: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_go_when_there_is_too_much() {
        let dir = std::env::temp_dir().join(format!("yfph_clips_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let list = dir.join("watch.json");
        let mut c = Clips::open(list.clone(), 25);
        for n in 0..4 {
            let path = dir.join(format!("{n}.mp4"));
            std::fs::write(&path, [0; 10]).expect("film");
            c.add(Clip {
                id: n.to_string(),
                name: "Living room".to_owned(),
                what: "Moved around".to_owned(),
                kind: "movement".to_owned(),
                at: n,
                secs: 15,
                path,
                bytes: 10,
            });
        }
        let ids = |c: &Clips| -> Vec<String> { c.newest(9).into_iter().map(|c| c.id).collect() };
        assert_eq!(ids(&c), ["3", "2"]);
        assert!(!dir.join("0.mp4").exists() && dir.join("3.mp4").exists());
        // It is all there after a restart, but not what the person deleted.
        std::fs::remove_file(dir.join("2.mp4")).expect("delete");
        assert_eq!(ids(&Clips::open(list, 25)), ["3"]);
        assert!(c.remove("3") && !dir.join("3.mp4").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

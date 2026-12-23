//! Virtual monitor management and crash-orphan cleanup (D1).

pub mod linux;
pub mod macos;
pub mod windows;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ScreenId(pub String);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScreenSpec {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub scale: f32,
    pub name: String,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum VScreenError {
    #[error("Virtual monitors are not supported on this desktop (mirror mode works instead).")]
    NotSupported,
    #[error("Virtual display driver needs one-time setup: {0}")]
    NeedsSetup(String),
    #[error("Virtual monitor not found: {0}")]
    NotFound(String),
    #[error("Virtual monitor failed: {0}")]
    Failed(String),
}

pub trait VScreens: Send {
    fn add(&mut self, s: ScreenSpec) -> Result<ScreenId, VScreenError>;
    fn change(&mut self, id: &ScreenId, s: ScreenSpec) -> Result<(), VScreenError>;
    fn remove(&mut self, id: &ScreenId) -> Result<(), VScreenError>;
    fn list(&self) -> Vec<(ScreenId, ScreenSpec)>;
}

/// Persists active virtual monitor IDs so crashes never leave orphan monitors behind on restart.
pub struct ManagedVScreens<V: VScreens> {
    inner: V,
    state_file: PathBuf,
    active: Vec<ScreenId>,
}

impl<V: VScreens> ManagedVScreens<V> {
    pub fn open(mut inner: V, data_dir: &Path) -> Self {
        let state_file = data_dir.join("vscreens.json");
        // Crash recovery: remove any virtual monitors left over from a killed prior run.
        if let Ok(raw) = std::fs::read_to_string(&state_file) {
            if let Ok(orphans) = serde_json::from_str::<Vec<ScreenId>>(&raw) {
                for id in orphans {
                    let _ = inner.remove(&id);
                }
            }
            let _ = std::fs::remove_file(&state_file);
        }
        Self {
            inner,
            state_file,
            active: Vec::new(),
        }
    }

    pub fn add(&mut self, spec: ScreenSpec) -> Result<ScreenId, VScreenError> {
        let id = self.inner.add(spec)?;
        self.active.push(id.clone());
        self.persist();
        Ok(id)
    }

    pub fn change(&mut self, id: &ScreenId, spec: ScreenSpec) -> Result<(), VScreenError> {
        self.inner.change(id, spec)
    }

    pub fn remove(&mut self, id: &ScreenId) -> Result<(), VScreenError> {
        let res = self.inner.remove(id);
        self.active.retain(|x| x != id);
        self.persist();
        res
    }

    pub fn remove_all(&mut self) {
        let ids = std::mem::take(&mut self.active);
        for id in ids {
            let _ = self.inner.remove(&id);
        }
        let _ = std::fs::remove_file(&self.state_file);
    }

    pub fn list(&self) -> Vec<(ScreenId, ScreenSpec)> {
        self.inner.list()
    }

    pub fn inner(&self) -> &V {
        &self.inner
    }

    fn persist(&self) {
        if self.active.is_empty() {
            let _ = std::fs::remove_file(&self.state_file);
            return;
        }
        if let Some(parent) = self.state_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.active) {
            let _ = std::fs::write(&self.state_file, json);
        }
    }
}

impl<V: VScreens> Drop for ManagedVScreens<V> {
    fn drop(&mut self) {
        self.remove_all();
    }
}

/// In-memory virtual monitor manager for tests and `--dry-run` proof runs.
#[derive(Default)]
pub struct RecordingVScreens {
    next_seq: u32,
    screens: HashMap<ScreenId, ScreenSpec>,
    pub removed_ids: Vec<ScreenId>,
}

impl VScreens for RecordingVScreens {
    fn add(&mut self, s: ScreenSpec) -> Result<ScreenId, VScreenError> {
        self.next_seq += 1;
        let id = ScreenId(format!("vscreen-{}", self.next_seq));
        self.screens.insert(id.clone(), s);
        Ok(id)
    }

    fn change(&mut self, id: &ScreenId, s: ScreenSpec) -> Result<(), VScreenError> {
        if !self.screens.contains_key(id) {
            return Err(VScreenError::NotFound(id.0.clone()));
        }
        self.screens.insert(id.clone(), s);
        Ok(())
    }

    fn remove(&mut self, id: &ScreenId) -> Result<(), VScreenError> {
        self.screens.remove(id);
        self.removed_ids.push(id.clone());
        Ok(())
    }

    fn list(&self) -> Vec<(ScreenId, ScreenSpec)> {
        self.screens
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }
}

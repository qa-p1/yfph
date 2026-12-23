use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::model::{DeviceId, DeviceKind};

const TRUST_FILE: &str = "trust.json";
const DEFAULT_PORT: u16 = 47110;

fn default_port() -> u16 {
    DEFAULT_PORT
}

mod key_serde {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S>(key: &[u8; 32], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&URL_SAFE_NO_PAD.encode(key))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<[u8; 32], D::Error>
    where
        D: Deserializer<'de>,
    {
        let encoded = String::deserialize(deserializer)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded.as_bytes())
            .map_err(serde::de::Error::custom)?;
        bytes
            .try_into()
            .map_err(|_| serde::de::Error::custom("expected 32-byte public key"))
    }
}

/// A paired, trusted peer device stored in `trust.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trusted {
    pub id: DeviceId,
    pub name: String,
    pub kind: DeviceKind,
    #[serde(with = "key_serde")]
    pub public_key: [u8; 32],
    #[serde(default)]
    pub last_addresses: Vec<String>,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<String>,
}

/// Persistent store of trusted peer devices backed by atomic `trust.json` writes.
#[derive(Debug)]
pub struct TrustStore {
    dir: PathBuf,
    path: PathBuf,
    entries: RwLock<Vec<Trusted>>,
}

impl TrustStore {
    /// Opens `trust.json` inside `dir`. Corrupt files are moved to `trust.json.broken`.
    pub fn open(dir: &Path) -> Result<Self, CoreError> {
        fs::create_dir_all(dir)?;
        let path = dir.join(TRUST_FILE);
        let entries = if path.exists() {
            match fs::read_to_string(&path)
                .ok()
                .and_then(|raw| serde_json::from_str::<Vec<Trusted>>(&raw).ok())
            {
                Some(list) => list,
                None => {
                    let broken = dir.join(format!("{TRUST_FILE}.broken"));
                    log::warn!("corrupt trust.json; moving to trust.json.broken");
                    let _ = fs::rename(&path, &broken);
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };

        Ok(Self {
            dir: dir.to_path_buf(),
            path,
            entries: RwLock::new(entries),
        })
    }

    /// Adds or updates a trusted device (deduplicated by device id or public key) and persists it.
    pub fn add(&self, t: Trusted) {
        let snapshot = {
            let mut guard = self.entries.write().unwrap_or_else(|e| e.into_inner());
            guard.retain(|existing| existing.id != t.id && existing.public_key != t.public_key);
            guard.push(t);
            guard.clone()
        };
        if let Err(err) = self.persist(&snapshot) {
            log::warn!("failed to persist trust store: {err}");
        }
    }

    /// Looks up a trusted device by its [`DeviceId`].
    pub fn get(&self, id: &DeviceId) -> Option<Trusted> {
        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
        guard.iter().find(|t| &t.id == id).cloned()
    }

    /// Looks up a trusted device by its 32-byte Curve25519 static public key.
    pub fn by_key(&self, key: &[u8; 32]) -> Option<Trusted> {
        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
        guard.iter().find(|t| &t.public_key == key).cloned()
    }

    /// Removes a trusted device by [`DeviceId`] and persists the change.
    pub fn remove(&self, id: &DeviceId) -> bool {
        let (removed, snapshot) = {
            let mut guard = self.entries.write().unwrap_or_else(|e| e.into_inner());
            let before = guard.len();
            guard.retain(|t| &t.id != id);
            let removed = guard.len() != before;
            (removed, removed.then(|| guard.clone()))
        };
        if let Some(list) = snapshot {
            if let Err(err) = self.persist(&list) {
                log::warn!("failed to persist trust store after remove: {err}");
            }
        }
        removed
    }

    /// Returns a snapshot of all trusted devices.
    pub fn list(&self) -> Vec<Trusted> {
        let guard = self.entries.read().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    }

    /// Updates a trusted device's display name if it exists.
    pub fn rename(&self, id: &DeviceId, name: String) -> bool {
        let snapshot = {
            let mut guard = self.entries.write().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = guard.iter_mut().find(|t| &t.id == id) {
                entry.name = name;
                Some(guard.clone())
            } else {
                None
            }
        };
        if let Some(list) = snapshot {
            if let Err(err) = self.persist(&list) {
                log::warn!("failed to persist trust store after rename: {err}");
            }
            true
        } else {
            false
        }
    }

    fn persist(&self, list: &[Trusted]) -> Result<(), CoreError> {
        fs::create_dir_all(&self.dir)?;
        let data = serde_json::to_vec_pretty(list)?;
        let tmp = self.dir.join(format!("{TRUST_FILE}.tmp"));
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&data)?;
            file.sync_all()?;
        }
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("yfph_trust_{label}_{nanos}"));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn trust_store_add_get_by_key_remove_and_reopen() {
        let dir = temp_dir("crud");
        let store = TrustStore::open(&dir).expect("open");
        let entry = Trusted {
            id: "pc-1".into(),
            name: "Desk PC".into(),
            kind: DeviceKind::Windows,
            public_key: [7u8; 32],
            last_addresses: vec!["192.168.1.10".into()],
            port: 47110,
            last_seen: Some("2026-12-22T12:00:00Z".into()),
        };

        store.add(entry.clone());
        assert_eq!(store.get(&"pc-1".into()), Some(entry.clone()));
        assert_eq!(store.by_key(&[7u8; 32]), Some(entry.clone()));
        assert_eq!(store.list().len(), 1);

        let reopened = TrustStore::open(&dir).expect("reopen");
        assert_eq!(reopened.get(&"pc-1".into()), Some(entry));
        assert!(reopened.remove(&"pc-1".into()));
        assert!(!reopened.remove(&"pc-1".into()));
        assert!(reopened.list().is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_trust_file_is_renamed_to_broken() {
        let dir = temp_dir("broken");
        fs::write(dir.join(TRUST_FILE), b"{not valid json").expect("write corrupt");

        let store = TrustStore::open(&dir).expect("open corrupt");
        assert!(store.list().is_empty());
        assert!(dir.join(format!("{TRUST_FILE}.broken")).exists());
        assert!(!dir.join(TRUST_FILE).exists());

        let _ = fs::remove_dir_all(&dir);
    }
}

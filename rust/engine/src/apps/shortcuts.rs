//! Per-app keyboard shortcut database loaded from `assets/shortcuts.json` (C4).

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppShortcuts {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub match_ids: Vec<String>,
    #[serde(default)]
    pub match_titles: Vec<String>,
    pub doc_url: String,
    #[serde(default)]
    pub windows: BTreeMap<String, Vec<u16>>,
    #[serde(default)]
    pub macos: BTreeMap<String, Vec<u16>>,
    #[serde(default)]
    pub linux: BTreeMap<String, Vec<u16>>,
}

impl AppShortcuts {
    pub fn keys_for_current_os(&self) -> &BTreeMap<String, Vec<u16>> {
        #[cfg(target_os = "macos")]
        {
            &self.macos
        }
        #[cfg(target_os = "windows")]
        {
            &self.windows
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            &self.linux
        }
    }

    pub fn action(&self, name: &str) -> Option<&[u16]> {
        self.keys_for_current_os().get(name).map(|v| v.as_slice())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Shortcuts {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub apps: Vec<AppShortcuts>,
}

impl Shortcuts {
    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(raw)
    }

    pub fn load_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::from_json(&raw).map_err(|e| e.to_string())
    }

    /// Resolves an app by exact/substring window title first (so Google Meet inside Chrome
    /// matches `meet` instead of generic `chrome`), then by process/bundle id.
    pub fn for_app(&self, id: &str) -> Option<&AppShortcuts> {
        self.for_app_and_title(id, "")
    }

    pub fn for_app_and_title(&self, id: &str, title: &str) -> Option<&AppShortcuts> {
        let id_low = id.to_lowercase();
        let title_low = title.to_lowercase();

        if !title_low.is_empty() {
            // Check title-specific apps first (e.g. Google Meet in a browser tab)
            if let Some(app) = self.apps.iter().find(|a| {
                a.id == "meet"
                    && a.match_titles
                        .iter()
                        .any(|t| title_low.contains(&t.to_lowercase()))
            }) {
                return Some(app);
            }
        }

        if let Some(app) = self.apps.iter().find(|a| {
            a.id.eq_ignore_ascii_case(&id_low)
                || a.match_ids.iter().any(|m| m.eq_ignore_ascii_case(&id_low))
        }) {
            return Some(app);
        }

        if !title_low.is_empty() {
            return self.apps.iter().find(|a| {
                a.match_titles
                    .iter()
                    .any(|t| title_low.contains(&t.to_lowercase()))
            });
        }
        None
    }
}

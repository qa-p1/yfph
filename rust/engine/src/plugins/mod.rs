//! Plugins: a folder with `plugin.json` and, if it does more than bring voices, layouts or sounds,
//! one Lua file. See `docs/plugins.md`.

pub mod lua;

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use yfph_core::model::JsonMap;

use crate::session::{load_json_or_default, write_json_atomic};
use lua::{Machine, Outside};

const LIST_FILE: &str = "plugins.json";
/// A plugin is small. More than this is something else.
const MOST_BYTES: u64 = 20 * 1024 * 1024;
const MOST_FILES: usize = 300;

/// The plugins that come with yfph. They are off until somebody adds them.
const BUNDLED: &[&[(&str, &str)]] = &[
    &[
        (
            "plugin.json",
            include_str!("../../../../examples/plugins/smart-lights/plugin.json"),
        ),
        (
            "main.lua",
            include_str!("../../../../examples/plugins/smart-lights/main.lua"),
        ),
    ],
    &[
        (
            "plugin.json",
            include_str!("../../../../examples/plugins/space-voices/plugin.json"),
        ),
        (
            "voices.json",
            include_str!("../../../../examples/plugins/space-voices/voices.json"),
        ),
    ],
    &[
        (
            "plugin.json",
            include_str!("../../../../examples/plugins/farming-layout/plugin.json"),
        ),
        (
            "layouts.json",
            include_str!("../../../../examples/plugins/farming-layout/layouts.json"),
        ),
    ],
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Named {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PluginSound {
    pub file: String,
    pub label: String,
    #[serde(default)]
    pub icon: String,
}

/// `plugin.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<String>,
    /// What the person fills in, like the address of a lamp.
    #[serde(default)]
    pub settings: Vec<Named>,
    #[serde(default)]
    pub steps: Vec<Named>,
    #[serde(default)]
    pub triggers: Vec<Named>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voices: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layouts: Option<String>,
    #[serde(default)]
    pub sounds: Vec<PluginSound>,
}

/// What a permission means, in words for the person. `None` for one that does not exist.
pub fn permission_text(p: &str) -> Option<String> {
    match p.split_once(':') {
        None => match p {
            "home" => Some("Talk to devices in your own network".to_owned()),
            "keys" => Some("Press keys on this computer".to_owned()),
            "sounds" => Some("Play sounds of your soundboard".to_owned()),
            "mic" => Some("Mute and unmute the mic".to_owned()),
            "camera" => Some("Turn the camera on and off".to_owned()),
            _ => None,
        },
        Some(("network", host)) if !host.is_empty() => Some(format!("Talk to {host}")),
        Some(("folder", dir)) if !dir.is_empty() => Some(format!("Read and write files in {dir}")),
        Some(("program", name)) if !name.is_empty() => Some(format!("Start the program {name}")),
        _ => None,
    }
}

fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 40
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A name of a file inside the folder of the plugin, and nothing else.
fn inside(name: &str) -> bool {
    let p = Path::new(name);
    !name.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
}

impl Manifest {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let m: Self = serde_json::from_str(raw)
            .map_err(|e| format!("plugin.json cannot be read, line {}: {e}", e.line()))?;
        if !plain_id(&m.id) {
            return Err("The id may only have small letters, digits, - and _.".to_owned());
        }
        if m.name.trim().is_empty() {
            return Err("plugin.json has no name.".to_owned());
        }
        if let Some(p) = m.permissions.iter().find(|p| permission_text(p).is_none()) {
            return Err(format!("yfph has no permission called {p}."));
        }
        let files = [&m.main, &m.voices, &m.layouts].into_iter().flatten();
        if let Some(f) = files
            .chain(m.sounds.iter().map(|s| &s.file))
            .find(|f| !inside(f))
        {
            return Err(format!("{f} is not in the folder of the plugin."));
        }
        if m.main.is_none() && !(m.steps.is_empty() && m.triggers.is_empty()) {
            return Err("Steps and triggers need a Lua file in \"main\".".to_owned());
        }
        Ok(m)
    }
}

/// What the person decided about a plugin.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    on: bool,
    #[serde(default)]
    allowed: Vec<String>,
    #[serde(default)]
    settings: BTreeMap<String, String>,
}

pub struct Plugin {
    pub m: Manifest,
    dir: PathBuf,
    kept: Kept,
    machine: Option<Arc<Machine>>,
    /// Why it does not run.
    problem: Option<String>,
}

impl Plugin {
    /// The permissions it wants and does not have.
    fn asks(&self) -> Vec<String> {
        self.m
            .permissions
            .iter()
            .filter(|p| !self.kept.allowed.contains(p))
            .cloned()
            .collect()
    }

    fn runs(&self) -> bool {
        self.kept.on && self.asks().is_empty() && self.problem.is_none()
    }

    fn show(&self) -> Value {
        json!({
            "id": self.m.id, "name": self.m.name, "version": self.m.version, "icon": self.m.icon,
            "about": self.m.about, "added": true, "on": self.kept.on, "runs": self.runs(),
            "permissions": self.m.permissions.iter().filter_map(|p| permission_text(p)).collect::<Vec<_>>(),
            "asks": self.asks().iter().filter_map(|p| permission_text(p)).collect::<Vec<_>>(),
            "problem": self.problem,
            "settings": self.m.settings.iter().map(|s| json!({
                "id": s.id, "name": s.name, "hint": s.hint,
                "value": self.kept.settings.get(&s.id).cloned().unwrap_or_default(),
            })).collect::<Vec<_>>(),
            "steps": self.m.steps, "triggers": self.m.triggers,
        })
    }

    fn list(&self, file: &Option<String>) -> Vec<Value> {
        let Some(f) = file.as_ref().filter(|_| self.runs()) else {
            return Vec::new();
        };
        std::fs::read_to_string(self.dir.join(f))
            .ok()
            .and_then(|raw| serde_json::from_str::<Vec<Value>>(&raw).ok())
            .unwrap_or_default()
    }
}

/// All plugins of this computer.
pub struct Plugins {
    home: PathBuf,
    keep: PathBuf,
    outside: Arc<dyn Outside>,
    all: Mutex<BTreeMap<String, Plugin>>,
}

impl Plugins {
    pub fn open(dir: &Path, outside: Arc<dyn Outside>) -> Arc<Self> {
        let me = Arc::new(Self {
            home: dir.join("plugins"),
            keep: dir.to_owned(),
            outside,
            all: Mutex::default(),
        });
        me.reload();
        me
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<String, Plugin>> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn home(&self) -> &Path {
        &self.home
    }

    fn save(&self, all: &BTreeMap<String, Plugin>) {
        let kept: BTreeMap<&String, &Kept> = all.iter().map(|(id, p)| (id, &p.kept)).collect();
        if let Err(e) = write_json_atomic(&self.keep, LIST_FILE, &kept) {
            log::warn!("plugins were not saved: {e}");
        }
    }

    /// Reads all folders again, so that a changed Lua file counts.
    pub fn reload(&self) {
        let mut kept: BTreeMap<String, Kept> = load_json_or_default(&self.keep, LIST_FILE);
        let mut all = BTreeMap::new();
        for d in std::fs::read_dir(&self.home)
            .into_iter()
            .flatten()
            .flatten()
        {
            let dir = d.path();
            let Ok(raw) = std::fs::read_to_string(dir.join("plugin.json")) else {
                continue;
            };
            let name = d.file_name().to_string_lossy().into_owned();
            let m = match Manifest::parse(&raw) {
                Ok(m) if m.id == name => m,
                Ok(m) => {
                    log::warn!("the folder {name} has the plugin {}", m.id);
                    continue;
                }
                Err(e) => {
                    // It is shown with its mistake, so that who writes it can mend it.
                    let mut p = broken(&name, &e);
                    p.dir = dir;
                    all.insert(name, p);
                    continue;
                }
            };
            let kept = kept.remove(&m.id).unwrap_or_default();
            let mut p = Plugin {
                m,
                dir,
                kept,
                machine: None,
                problem: None,
            };
            self.start(&mut p);
            all.insert(p.m.id.clone(), p);
        }
        *self.lock() = all;
    }

    /// Runs the Lua file if everything is allowed.
    fn start(&self, p: &mut Plugin) {
        p.machine = None;
        p.problem = None;
        if !p.runs() {
            return;
        }
        let Some(main) = &p.m.main else { return };
        let code = match std::fs::read_to_string(p.dir.join(main)) {
            Ok(c) => c,
            Err(_) => {
                p.problem = Some(format!("{main} is missing."));
                return;
            }
        };
        match Machine::start(
            &p.m,
            &code,
            &p.dir,
            p.kept.settings.clone(),
            Arc::clone(&self.outside),
        ) {
            Ok(m) => p.machine = Some(m),
            Err(e) => p.problem = Some(e),
        }
    }

    /// For the page: the added ones and the ones that come with yfph.
    pub fn show(&self) -> Vec<Value> {
        let all = self.lock();
        let mut out: Vec<Value> = all.values().map(Plugin::show).collect();
        for m in BUNDLED.iter().filter_map(|b| Manifest::parse(b[0].1).ok()) {
            if !all.contains_key(&m.id) {
                out.push(json!({
                    "id": m.id, "name": m.name, "icon": m.icon, "about": m.about,
                    "version": m.version, "added": false,
                    "permissions": m.permissions.iter().filter_map(|p| permission_text(p)).collect::<Vec<_>>(),
                }));
            }
        }
        out
    }

    /// Adds one that comes with yfph.
    pub fn get(&self, id: &str) -> Result<(), String> {
        let files = BUNDLED
            .iter()
            .find(|b| Manifest::parse(b[0].1).is_ok_and(|m| m.id == id))
            .ok_or("That plugin does not come with yfph.")?;
        let files = files
            .iter()
            .map(|(n, t)| ((*n).to_owned(), t.as_bytes().to_vec()))
            .collect();
        self.put(files).map(|_| ())
    }

    /// Adds one from a folder or a zip. Gives its id.
    pub fn add(&self, from: &Path) -> Result<String, String> {
        let files = if from.is_dir() {
            read_folder(from)?
        } else {
            let size = std::fs::metadata(from).map_err(|_| "That file is gone.")?;
            if size.len() > MOST_BYTES {
                return Err("That is too large for a plugin.".to_owned());
            }
            let raw = std::fs::read(from).map_err(|e| e.to_string())?;
            read_zip(&raw)?
        };
        self.put(files)
    }

    fn put(&self, files: Vec<(String, Vec<u8>)>) -> Result<String, String> {
        let raw = files
            .iter()
            .find(|(n, _)| n == "plugin.json")
            .ok_or("There is no plugin.json in it.")?;
        let m = Manifest::parse(&String::from_utf8_lossy(&raw.1))?;
        let dir = self.home.join(&m.id);
        let mut all = self.lock();
        // Its Lua file must not run while it is replaced.
        let old = all.remove(&m.id);
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        }
        for (name, bytes) in &files {
            let at = dir.join(name);
            if let Some(up) = at.parent() {
                std::fs::create_dir_all(up).map_err(|e| e.to_string())?;
            }
            std::fs::write(&at, bytes).map_err(|e| e.to_string())?;
        }
        // A new version keeps what was allowed. What it wants on top of that is asked for.
        let mut kept = old.map(|p| p.kept).unwrap_or_default();
        kept.on = true;
        let mut p = Plugin {
            m,
            dir,
            kept,
            machine: None,
            problem: None,
        };
        self.start(&mut p);
        let id = p.m.id.clone();
        all.insert(id.clone(), p);
        self.save(&all);
        Ok(id)
    }

    fn change(&self, id: &str, how: impl FnOnce(&mut Plugin)) -> Result<(), String> {
        let mut all = self.lock();
        let p = all.get_mut(id).ok_or("That plugin is gone.")?;
        how(p);
        self.start(p);
        self.save(&all);
        Ok(())
    }

    /// Allows everything that it asks for now.
    pub fn allow(&self, id: &str) -> Result<(), String> {
        self.change(id, |p| p.kept.allowed = p.m.permissions.clone())
    }

    pub fn set_on(&self, id: &str, on: bool) -> Result<(), String> {
        self.change(id, |p| p.kept.on = on)
    }

    pub fn set(&self, id: &str, key: &str, value: &str) -> Result<(), String> {
        self.change(id, |p| {
            p.kept
                .settings
                .insert(key.to_owned(), value.trim().to_owned());
        })
    }

    /// Takes it away with everything it kept.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        let mut all = self.lock();
        let p = all.remove(id).ok_or("That plugin is gone.")?;
        let dir = p.dir.clone();
        drop(p);
        std::fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
        self.save(&all);
        Ok(())
    }

    /// Runs a step. It may take a moment, so call it from a thread.
    pub fn step(&self, id: &str, step: &str, args: &JsonMap) -> Result<(), String> {
        let m = {
            let all = self.lock();
            let p = all.get(id).ok_or("That plugin is not here any more.")?;
            if let Some(why) = &p.problem {
                return Err(why.clone());
            }
            if !p.asks().is_empty() {
                return Err(format!("Allow {} on this computer first.", p.m.name));
            }
            p.machine
                .clone()
                .filter(|_| p.kept.on)
                .ok_or_else(|| format!("{} is off.", p.m.name))?
        };
        m.step(step, args)
    }

    pub fn voices(&self) -> Vec<Value> {
        self.lock()
            .values()
            .flat_map(|p| p.list(&p.m.voices))
            .collect()
    }

    pub fn layouts(&self) -> Vec<Value> {
        self.lock()
            .values()
            .flat_map(|p| p.list(&p.m.layouts))
            .collect()
    }

    /// The sounds of all plugins: page, label, icon and file.
    pub fn sounds(&self) -> Vec<(String, PluginSound, PathBuf)> {
        self.lock()
            .values()
            .filter(|p| p.runs())
            .flat_map(|p| {
                p.m.sounds
                    .iter()
                    .map(|s| (p.m.name.clone(), s.clone(), p.dir.join(&s.file)))
            })
            .collect()
    }

    /// Makes the folder of a new plugin to begin with.
    pub fn template(&self) -> Result<PathBuf, String> {
        let dir = self.home.join("my-plugin");
        if !dir.exists() {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = |n: &str, t: &str| std::fs::write(dir.join(n), t).map_err(|e| e.to_string());
            file("plugin.json", include_str!("template.json"))?;
            file("main.lua", include_str!("template.lua"))?;
            file("README.md", include_str!("../../../../docs/plugins.md"))?;
        }
        self.reload();
        Ok(dir)
    }
}

fn broken(name: &str, why: &str) -> Plugin {
    Plugin {
        m: Manifest {
            id: name.to_owned(),
            name: name.to_owned(),
            version: String::new(),
            icon: "warning".to_owned(),
            about: String::new(),
            permissions: Vec::new(),
            main: None,
            settings: Vec::new(),
            steps: Vec::new(),
            triggers: Vec::new(),
            voices: None,
            layouts: None,
            sounds: Vec::new(),
        },
        dir: PathBuf::new(),
        kept: Kept::default(),
        machine: None,
        problem: Some(why.to_owned()),
    }
}

type Files = Vec<(String, Vec<u8>)>;

fn read_folder(dir: &Path) -> Result<Files, String> {
    fn walk(at: &Path, root: &Path, left: &mut u64, out: &mut Files) -> Result<(), String> {
        for e in std::fs::read_dir(at).map_err(|e| e.to_string())?.flatten() {
            let (path, kind) = (e.path(), e.file_type().map_err(|e| e.to_string())?);
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                walk(&path, root, left, out)?;
            } else if kind.is_file() {
                let size = e.metadata().map_err(|e| e.to_string())?.len();
                *left = left
                    .checked_sub(size)
                    .filter(|_| out.len() < MOST_FILES)
                    .ok_or("That is too large for a plugin.")?;
                let name = path.strip_prefix(root).map_err(|e| e.to_string())?;
                out.push((
                    name.to_string_lossy().replace('\\', "/"),
                    std::fs::read(&path).map_err(|e| e.to_string())?,
                ));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut { MOST_BYTES }, &mut out)?;
    Ok(out)
}

fn read_zip(raw: &[u8]) -> Result<Files, String> {
    let bad = |_| "That is not a zip file.".to_owned();
    let mut z = zip::ZipArchive::new(Cursor::new(raw)).map_err(bad)?;
    if z.len() > MOST_FILES {
        return Err("That is too large for a plugin.".to_owned());
    }
    let mut out = Vec::new();
    let mut left = MOST_BYTES;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(bad)?;
        if f.is_dir() {
            continue;
        }
        // Names that point out of the folder are left out.
        let Some(name) = f.enclosed_name() else {
            return Err("That zip wants to write outside of its folder.".to_owned());
        };
        let name = name.to_string_lossy().replace('\\', "/");
        let mut bytes = Vec::new();
        (&mut f)
            .take(left + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "That zip is damaged.")?;
        left = left
            .checked_sub(bytes.len() as u64)
            .ok_or("That is too large for a plugin.")?;
        out.push((name, bytes));
    }
    // Most zips have one folder with everything in it.
    let top = out
        .iter()
        .find(|(n, _)| n.ends_with("/plugin.json") && n.matches('/').count() == 1)
        .map(|(n, _)| n.trim_end_matches("plugin.json").to_owned());
    if let Some(top) = top {
        out = out
            .into_iter()
            .filter_map(|(n, b)| Some((n.strip_prefix(&top)?.to_owned(), b)))
            .collect();
    }
    Ok(out)
}

#[cfg(test)]
mod tests;

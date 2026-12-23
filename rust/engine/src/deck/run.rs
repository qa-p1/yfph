//! Deck macro runner, authoritative `rev` / `scriptAllowed` enforcement, two-state button sync,
//! and front-app Slides key dispatcher (C5).

use std::collections::HashMap;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use yfph_core::model::{Deck, DeckButton, DeckStep, MediaKey};

use crate::apps::{FrontApp, Shortcuts};
use crate::deck::obs::{ObsAction, ObsClient, ObsState};
use crate::deck::window::{place_front_window, WindowPlace};
use crate::input::InputSink;

/// Detailed failure reported back to the phone when a Deck step fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckStepFailure {
    pub button_id: String,
    pub step_index: usize,
    pub kind: String,
    pub reason: String,
}

/// Outcome of running a Deck button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckRunOutcome {
    Completed,
    Cancelled,
    NotFound,
    Failed(DeckStepFailure),
}

/// Platform / host side effects invoked by Deck steps (mockable in tests).
pub trait DeckActionHost: Send + Sync {
    fn set_volume(&self, to: f64) -> Result<(), String>;
    fn adjust_volume(&self, by: f64) -> Result<(), String>;
    fn play_sound(&self, path: &str, volume: f64) -> Result<(), String>;
    fn open_app(&self, path: Option<&str>, name: Option<&str>) -> Result<(), String>;
    fn open_website(&self, url: &str) -> Result<(), String>;
    fn open_file(&self, path: &str) -> Result<(), String>;
    fn place_window(&self, place: WindowPlace) -> Result<(), String>;
    fn lock_screen(&self) -> Result<(), String>;
    fn sleep_computer(&self) -> Result<(), String>;
    fn obs_action(&self, action: &ObsAction) -> Result<ObsState, String>;
    fn obs_state(&self) -> ObsState;
    fn run_script(&self, path: &str, args: &[String]) -> Result<(), String>;
}

/// Production desktop implementation of [`DeckActionHost`].
pub struct SystemDeckHost {
    obs: Mutex<ObsClient>,
    volume: Mutex<f64>,
}

impl Default for SystemDeckHost {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemDeckHost {
    pub fn new() -> Self {
        Self {
            obs: Mutex::new(ObsClient::default()),
            volume: Mutex::new(0.5),
        }
    }

    pub fn volume(&self) -> f64 {
        *self.volume.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl DeckActionHost for SystemDeckHost {
    fn set_volume(&self, to: f64) -> Result<(), String> {
        let clamped = to.clamp(0.0, 1.0);
        *self.volume.lock().unwrap_or_else(|e| e.into_inner()) = clamped;
        #[cfg(target_os = "linux")]
        {
            let pct = format!("{}%", (clamped * 100.0).round() as u32);
            let _ = Command::new("pactl")
                .args(["set-sink-volume", "@DEFAULT_SINK@", &pct])
                .status();
        }
        #[cfg(target_os = "macos")]
        {
            let pct = (clamped * 100.0).round() as u32;
            let _ = Command::new("osascript")
                .args(["-e", &format!("set volume output volume {pct}")])
                .status();
        }
        Ok(())
    }

    fn adjust_volume(&self, by: f64) -> Result<(), String> {
        let next = (*self.volume.lock().unwrap_or_else(|e| e.into_inner()) + by).clamp(0.0, 1.0);
        self.set_volume(next)
    }

    fn play_sound(&self, path: &str, _volume: f64) -> Result<(), String> {
        if path.trim().is_empty() {
            return Err("No sound file was chosen.".to_owned());
        }
        if !std::path::Path::new(path).exists() {
            return Err(format!("Sound file not found: {path}"));
        }
        #[cfg(target_os = "linux")]
        {
            let _ = Command::new("paplay").arg(path).spawn();
        }
        #[cfg(target_os = "macos")]
        {
            let _ = Command::new("afplay").arg(path).spawn();
        }
        Ok(())
    }

    fn open_app(&self, path: Option<&str>, name: Option<&str>) -> Result<(), String> {
        let target = path
            .filter(|s| !s.trim().is_empty())
            .or_else(|| name.filter(|s| !s.trim().is_empty()))
            .ok_or_else(|| "App step needs an app name or path.".to_owned())?;
        #[cfg(target_os = "macos")]
        {
            Command::new("open")
                .args(["-a", target])
                .spawn()
                .map_err(|e| format!("Could not open {target}: {e}"))?;
        }
        #[cfg(target_os = "windows")]
        {
            Command::new("cmd")
                .args(["/C", "start", "", target])
                .spawn()
                .map_err(|e| format!("Could not open {target}: {e}"))?;
        }
        #[cfg(target_os = "linux")]
        {
            Command::new(target)
                .spawn()
                .or_else(|_| Command::new("xdg-open").arg(target).spawn())
                .map_err(|e| format!("Could not open {target}: {e}"))?;
        }
        Ok(())
    }

    fn open_website(&self, url: &str) -> Result<(), String> {
        let trimmed = url.trim();
        if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
            return Err("Website address must start with https:// or http://.".to_owned());
        }
        open_target(trimmed)
    }

    fn open_file(&self, path: &str) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("File path is empty.".to_owned());
        }
        open_target(trimmed)
    }

    fn place_window(&self, place: WindowPlace) -> Result<(), String> {
        place_front_window(place)
    }

    fn lock_screen(&self) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            Command::new("rundll32.exe")
                .args(["user32.dll,LockWorkStation"])
                .spawn()
                .map_err(|e| format!("Could not lock computer: {e}"))?;
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("pmset")
                .arg("displaysleepnow")
                .spawn()
                .map_err(|e| format!("Could not lock computer: {e}"))?;
        }
        #[cfg(target_os = "linux")]
        {
            Command::new("loginctl")
                .arg("lock-session")
                .spawn()
                .map_err(|e| format!("Could not lock computer: {e}"))?;
        }
        Ok(())
    }

    fn sleep_computer(&self) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            Command::new("rundll32.exe")
                .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                .spawn()
                .map_err(|e| format!("Could not sleep computer: {e}"))?;
        }
        #[cfg(target_os = "macos")]
        {
            Command::new("pmset")
                .arg("sleepnow")
                .spawn()
                .map_err(|e| format!("Could not sleep computer: {e}"))?;
        }
        #[cfg(target_os = "linux")]
        {
            Command::new("systemctl")
                .arg("suspend")
                .spawn()
                .map_err(|e| format!("Could not sleep computer: {e}"))?;
        }
        Ok(())
    }

    fn obs_action(&self, action: &ObsAction) -> Result<ObsState, String> {
        let mut client = self.obs.lock().unwrap_or_else(|e| e.into_inner());
        client.send(action)
    }

    fn obs_state(&self) -> ObsState {
        self.obs.lock().unwrap_or_else(|e| e.into_inner()).state()
    }

    fn run_script(&self, path: &str, args: &[String]) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("Script path is empty.".to_owned());
        }
        let status = Command::new(trimmed)
            .args(args)
            .status()
            .map_err(|e| format!("Could not run script: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("Script exited with status {}.", status))
        }
    }
}

fn open_target(target: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(target);
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", "", target]);
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(target);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open target: {e}"))
}

/// Runs Deck buttons with cancellation on re-press, enforces authoritative `rev` & `scriptAllowed`,
/// and computes two-state button active state.
pub struct DeckRunner {
    deck: Arc<Mutex<Deck>>,
    input: Arc<Mutex<Box<dyn InputSink>>>,
    host: Arc<dyn DeckActionHost>,
    running: Arc<Mutex<HashMap<String, watch::Sender<bool>>>>,
}

impl DeckRunner {
    pub fn new(
        deck: Deck,
        input: Arc<Mutex<Box<dyn InputSink>>>,
        host: Arc<dyn DeckActionHost>,
    ) -> Self {
        Self {
            deck: Arc::new(Mutex::new(deck)),
            input,
            host,
            running: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn deck(&self) -> Deck {
        self.deck.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn host(&self) -> &Arc<dyn DeckActionHost> {
        &self.host
    }

    /// Applies a `deck.put` or local save with authoritative `rev` check and `scriptAllowed` protection.
    ///
    /// - If `incoming.rev < current.rev`, refuses the update and returns `Err(current_deck)`.
    /// - A phone (`from_phone == true`) can NEVER set `script_allowed = true` on a button.
    /// - Changing a button's script path ALWAYS clears `script_allowed` (even from the computer).
    pub fn apply_put(&self, mut incoming: Deck, from_phone: bool) -> Result<Deck, Deck> {
        let mut cur = self.deck.lock().unwrap_or_else(|e| e.into_inner());
        if incoming.rev < cur.rev {
            return Err(cur.clone());
        }

        let prev_scripts = collect_button_scripts(&cur);
        for page in &mut incoming.pages {
            sanitize_buttons(&mut page.buttons, &prev_scripts, from_phone);
        }

        incoming.rev = incoming.rev.max(cur.rev) + 1;
        *cur = incoming.clone();
        Ok(incoming)
    }

    /// Runs a button's steps in order. Pressing the same button again while it is running cancels it.
    pub async fn run(&self, button_id: &str, long: bool) -> DeckRunOutcome {
        // Toggle-cancel if this button is already running.
        {
            let mut active = self.running.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cancel_tx) = active.remove(button_id) {
                let _ = cancel_tx.send(true);
                return DeckRunOutcome::Cancelled;
            }
        }

        let button = {
            let deck = self.deck.lock().unwrap_or_else(|e| e.into_inner());
            find_button(&deck, button_id).cloned()
        };
        let Some(button) = button else {
            return DeckRunOutcome::NotFound;
        };

        let steps: &[DeckStep] = if long && !button.hold.is_empty() {
            &button.hold
        } else {
            &button.tap
        };

        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        {
            let mut active = self.running.lock().unwrap_or_else(|e| e.into_inner());
            active.insert(button_id.to_owned(), cancel_tx);
        }

        let mut outcome = DeckRunOutcome::Completed;
        for (idx, step) in steps.iter().enumerate() {
            if *cancel_rx.borrow() {
                outcome = DeckRunOutcome::Cancelled;
                break;
            }
            match self.exec_step(&button, idx, step, &mut cancel_rx).await {
                Ok(true) => {}
                Ok(false) => {
                    outcome = DeckRunOutcome::Cancelled;
                    break;
                }
                Err(reason) => {
                    outcome = DeckRunOutcome::Failed(DeckStepFailure {
                        button_id: button.id.clone(),
                        step_index: idx,
                        kind: step.kind.clone(),
                        reason,
                    });
                    break;
                }
            }
        }

        {
            let mut active = self.running.lock().unwrap_or_else(|e| e.into_inner());
            active.remove(button_id);
        }
        outcome
    }

    /// Computes whether a two-state button should display its alternate face (`alt`) based on
    /// real system mute and live OBS state.
    pub fn button_alt_active(
        &self,
        button: &DeckButton,
        computer_muted: bool,
        obs: &ObsState,
    ) -> bool {
        if button.alt.is_none() {
            return false;
        }
        for step in &button.tap {
            match step.kind.as_str() {
                "media" => {
                    if step.args.get("k").and_then(|v| v.as_str()) == Some("mute") {
                        return computer_muted;
                    }
                }
                "obs" => {
                    let act = step.args.get("do").and_then(|v| v.as_str()).unwrap_or("");
                    let name = step.args.get("name").and_then(|v| v.as_str());
                    match act.to_ascii_lowercase().as_str() {
                        "stream" | "toggle_stream" | "live" => return obs.streaming,
                        "record" | "toggle_record" => return obs.recording,
                        "scene" | "set_scene" => {
                            if let (Some(target), Some(cur)) = (name, obs.current_scene.as_deref())
                            {
                                return cur.eq_ignore_ascii_case(target);
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        false
    }

    async fn exec_step(
        &self,
        button: &DeckButton,
        _idx: usize,
        step: &DeckStep,
        cancel_rx: &mut watch::Receiver<bool>,
    ) -> Result<bool, String> {
        match step.kind.as_str() {
            "keys" => {
                let codes = parse_key_codes(step)?;
                if codes.is_empty() {
                    return Err("Keys step has no key codes.".to_owned());
                }
                let mut sink = self.input.lock().unwrap_or_else(|e| e.into_inner());
                for &hid in &codes {
                    sink.key(hid, true);
                }
                for &hid in codes.iter().rev() {
                    sink.key(hid, false);
                }
                Ok(true)
            }
            "text" => {
                let s = step.args.get("s").and_then(|v| v.as_str()).unwrap_or("");
                let mut sink = self.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.text(s, 0);
                Ok(true)
            }
            "wait" => {
                let ms = step
                    .args
                    .get("ms")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0)
                    .min(60_000);
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_millis(ms)) => Ok(true),
                    res = cancel_rx.changed() => {
                        let _ = res;
                        Ok(false)
                    }
                }
            }
            "media" => {
                let k_str = step
                    .args
                    .get("k")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Media step needs a key name.".to_owned())?;
                let mk = parse_media_key(k_str)?;
                let mut sink = self.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.media(mk);
                Ok(true)
            }
            "volume" => {
                if let Some(to) = step.args.get("to").and_then(|v| v.as_f64()) {
                    self.host.set_volume(to)?;
                } else if let Some(by) = step.args.get("by").and_then(|v| v.as_f64()) {
                    self.host.adjust_volume(by)?;
                } else {
                    return Err("Volume step needs 'to' or 'by'.".to_owned());
                }
                Ok(true)
            }
            "sound" => {
                let path = step.args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let vol = step
                    .args
                    .get("volume")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                self.host.play_sound(path, vol)?;
                Ok(true)
            }
            "app" => {
                let path = step.args.get("path").and_then(|v| v.as_str());
                let name = step.args.get("name").and_then(|v| v.as_str());
                self.host.open_app(path, name)?;
                Ok(true)
            }
            "website" => {
                let url = step.args.get("url").and_then(|v| v.as_str()).unwrap_or("");
                self.host.open_website(url)?;
                Ok(true)
            }
            "file" => {
                let path = step.args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                self.host.open_file(path)?;
                Ok(true)
            }
            "window" => {
                let raw = step
                    .args
                    .get("place")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let place = WindowPlace::parse(raw)
                    .ok_or_else(|| format!("Unknown window placement: {raw}"))?;
                self.host.place_window(place)?;
                Ok(true)
            }
            "lock" => {
                self.host.lock_screen()?;
                Ok(true)
            }
            "sleep" => {
                self.host.sleep_computer()?;
                Ok(true)
            }
            "obs" => {
                let act = step.args.get("do").and_then(|v| v.as_str()).unwrap_or("");
                let name = step.args.get("name").and_then(|v| v.as_str());
                let parsed = ObsAction::parse(act, name)?;
                let _ = self.host.obs_action(&parsed)?;
                Ok(true)
            }
            "script" => {
                if !button.script_allowed {
                    return Err(
                        "Approve this script on your computer before running it.".to_owned()
                    );
                }
                let path = step.args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                let args: Vec<String> = step
                    .args
                    .get("args")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                self.host.run_script(path, &args)?;
                Ok(true)
            }
            other => Err(format!("Unsupported Deck step kind: {other}")),
        }
    }
}

/// Sends the Slides action (`next`, `back`, `black`, `white`, `start`, `end`) using the focused
/// presentation app's shortcut table (or standard fallback keys when unknown).
pub fn dispatch_slide_action(
    action: &str,
    front: Option<&FrontApp>,
    shortcuts: &Shortcuts,
    input: &mut dyn InputSink,
) -> bool {
    let norm = action.trim().to_ascii_lowercase();
    let app_codes = front
        .and_then(|f| shortcuts.for_app_and_title(&f.id, &f.title))
        .and_then(|sc| sc.action(&norm))
        .map(|s| s.to_vec());

    let codes = app_codes.or_else(|| default_slide_keys(&norm));
    let Some(codes) = codes else {
        return false;
    };
    for &hid in &codes {
        input.key(hid, true);
    }
    for &hid in codes.iter().rev() {
        input.key(hid, false);
    }
    true
}

fn default_slide_keys(action: &str) -> Option<Vec<u16>> {
    match action {
        "next" => Some(vec![0x4F]),  // Right arrow
        "back" => Some(vec![0x50]),  // Left arrow
        "black" => Some(vec![0x05]), // B
        "white" => Some(vec![0x1A]), // W
        "start" => Some(vec![0x3E]), // F5
        "end" => Some(vec![0x29]),   // Escape
        _ => None,
    }
}

fn parse_key_codes(step: &DeckStep) -> Result<Vec<u16>, String> {
    let arr = step
        .args
        .get("codes")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Keys step needs a 'codes' list.".to_owned())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(n) = item.as_u64() {
            if let Ok(hid) = u16::try_from(n) {
                out.push(hid);
            }
        }
    }
    Ok(out)
}

fn parse_media_key(raw: &str) -> Result<MediaKey, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "play" | "play_pause" => Ok(MediaKey::Play),
        "next" => Ok(MediaKey::Next),
        "prev" | "previous" => Ok(MediaKey::Prev),
        "mute" => Ok(MediaKey::Mute),
        "up" | "vol_up" => Ok(MediaKey::Up),
        "down" | "vol_down" => Ok(MediaKey::Down),
        _ => Err(format!("Unknown media key: {raw}")),
    }
}

fn find_button<'a>(deck: &'a Deck, id: &str) -> Option<&'a DeckButton> {
    for page in &deck.pages {
        if let Some(b) = find_button_in_slice(&page.buttons, id) {
            return Some(b);
        }
    }
    None
}

fn find_button_in_slice<'a>(buttons: &'a [DeckButton], id: &str) -> Option<&'a DeckButton> {
    for btn in buttons {
        if btn.id == id {
            return Some(btn);
        }
        if let Some(children) = &btn.folder {
            if let Some(found) = find_button_in_slice(children, id) {
                return Some(found);
            }
        }
    }
    None
}

fn extract_script_paths(btn: &DeckButton) -> Vec<String> {
    btn.tap
        .iter()
        .chain(btn.hold.iter())
        .filter(|s| s.kind == "script")
        .map(|s| {
            s.args
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned()
        })
        .collect()
}

fn collect_button_scripts(deck: &Deck) -> HashMap<String, (bool, Vec<String>)> {
    let mut map = HashMap::new();
    for page in &deck.pages {
        collect_slice_scripts(&page.buttons, &mut map);
    }
    map
}

fn collect_slice_scripts(buttons: &[DeckButton], map: &mut HashMap<String, (bool, Vec<String>)>) {
    for btn in buttons {
        map.insert(
            btn.id.clone(),
            (btn.script_allowed, extract_script_paths(btn)),
        );
        if let Some(children) = &btn.folder {
            collect_slice_scripts(children, map);
        }
    }
}

fn sanitize_buttons(
    buttons: &mut [DeckButton],
    prev_scripts: &HashMap<String, (bool, Vec<String>)>,
    from_phone: bool,
) {
    for btn in buttons {
        let new_paths = extract_script_paths(btn);
        match prev_scripts.get(&btn.id) {
            Some((prev_allowed, prev_paths)) => {
                if &new_paths != prev_paths {
                    // Changing a script path ALWAYS clears script_allowed.
                    btn.script_allowed = false;
                } else if from_phone {
                    // Phone can never turn script_allowed on; only preserve existing computer approval.
                    btn.script_allowed = *prev_allowed;
                }
            }
            None => {
                if from_phone {
                    btn.script_allowed = false;
                }
            }
        }
        if let Some(children) = &mut btn.folder {
            sanitize_buttons(children, prev_scripts, from_phone);
        }
    }
}

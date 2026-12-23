//! Deck macro runner, authoritative `rev` / `scriptAllowed` enforcement, two-state button sync,
//! and front-app Slides key dispatcher (C5).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;
use yfph_core::model::{Deck, DeckButton, DeckStep, MediaKey};

use crate::apps::{audio, system, FrontApp, Shortcuts};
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
    /// Asks OBS what it does right now.
    fn obs_look(&self) -> Result<ObsState, String> {
        Ok(self.obs_state())
    }
    fn run_script(&self, path: &str, args: &[String]) -> Result<(), String>;
    /// The sound of one app.
    fn mute_app(&self, name: &str, muted: bool) -> Result<(), String> {
        Err(format!("Not here: {name} {muted}"))
    }
    /// Whether something plays right now.
    fn plays(&self) -> bool {
        false
    }
    /// A step that a plugin brings.
    fn plugin(&self, id: &str, step: &str, args: &yfph_core::model::JsonMap) -> Result<(), String> {
        let _ = args;
        Err(format!("Not here: {id} {step}"))
    }
    /// Something that yfph itself does, like muting the microphone.
    fn own(&self, what: &str, id: &str) -> Result<(), String> {
        Err(format!("Not here: {what} {id}"))
    }
}

/// What does the things of yfph itself.
pub type DoOwn = Box<dyn Fn(&str, &str) -> Result<(), String> + Send + Sync>;

/// What plays a sound of the soundboard by its id.
pub type PlaySound = Box<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

/// What runs a step of a plugin.
pub type DoPlugin =
    Box<dyn Fn(&str, &str, &yfph_core::model::JsonMap) -> Result<(), String> + Send + Sync>;

/// Production desktop implementation of [`DeckActionHost`].
#[derive(Default)]
pub struct SystemDeckHost {
    obs: Mutex<ObsClient>,
    sounds: std::sync::OnceLock<PlaySound>,
    own: std::sync::OnceLock<DoOwn>,
    plugins: std::sync::OnceLock<DoPlugin>,
}

impl SystemDeckHost {
    pub fn new() -> Self {
        Self::default()
    }

    /// Set once the soundboard is there.
    pub fn set_sounds(&self, play: PlaySound) {
        let _ = self.sounds.set(play);
    }

    pub fn set_plugins(&self, act: DoPlugin) {
        let _ = self.plugins.set(act);
    }

    pub fn set_own(&self, act: DoOwn) {
        let _ = self.own.set(act);
    }
}

impl DeckActionHost for SystemDeckHost {
    fn set_volume(&self, to: f64) -> Result<(), String> {
        audio::set_volume(to as f32)
    }

    fn adjust_volume(&self, by: f64) -> Result<(), String> {
        audio::set_volume(audio::volume()?.0 + by as f32)
    }

    fn play_sound(&self, id: &str, _volume: f64) -> Result<(), String> {
        match self.sounds.get() {
            Some(play) => play(id),
            None => Err("The soundboard is not ready yet.".to_owned()),
        }
    }

    fn open_app(&self, path: Option<&str>, name: Option<&str>) -> Result<(), String> {
        let what = [path, name]
            .into_iter()
            .flatten()
            .find(|s| !s.trim().is_empty())
            .ok_or("No app was chosen.")?;
        system::open_app(what)
    }

    fn open_website(&self, url: &str) -> Result<(), String> {
        let url = url.trim();
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("A website starts with https:// or http://.".to_owned());
        }
        system::open(url)
    }

    fn open_file(&self, path: &str) -> Result<(), String> {
        if !std::path::Path::new(path.trim()).exists() {
            return Err(format!("{path} is not there any more."));
        }
        system::open(path)
    }

    fn place_window(&self, place: WindowPlace) -> Result<(), String> {
        place_front_window(place)
    }

    fn lock_screen(&self) -> Result<(), String> {
        system::lock()
    }

    fn sleep_computer(&self) -> Result<(), String> {
        system::sleep()
    }

    fn obs_action(&self, action: &ObsAction) -> Result<ObsState, String> {
        let mut client = self.obs.lock().unwrap_or_else(|e| e.into_inner());
        client.send(action)
    }

    fn obs_state(&self) -> ObsState {
        self.obs.lock().unwrap_or_else(|e| e.into_inner()).state()
    }

    fn obs_look(&self) -> Result<ObsState, String> {
        self.obs.lock().unwrap_or_else(|e| e.into_inner()).look()
    }

    fn run_script(&self, path: &str, args: &[String]) -> Result<(), String> {
        system::script(path, args)
    }

    fn mute_app(&self, name: &str, muted: bool) -> Result<(), String> {
        let want = name.trim().to_lowercase();
        let all = audio::apps()?;
        let hits: Vec<_> = all
            .iter()
            .filter(|a| !want.is_empty() && a.name.to_lowercase().contains(&want))
            .collect();
        if hits.is_empty() {
            return Err(format!("{name} makes no sound right now."));
        }
        hits.iter()
            .try_for_each(|a| audio::set_app(&a.id, a.volume, muted))
    }

    fn plays(&self) -> bool {
        crate::apps::playing::now().is_some_and(|p| p.playing)
    }

    fn plugin(&self, id: &str, step: &str, args: &yfph_core::model::JsonMap) -> Result<(), String> {
        match self.plugins.get() {
            Some(act) => act(id, step, args),
            None => Err("yfph is still starting.".to_owned()),
        }
    }

    fn own(&self, what: &str, id: &str) -> Result<(), String> {
        match self.own.get() {
            Some(act) => act(what, id),
            None => Err("yfph is still starting.".to_owned()),
        }
    }
}

/// The keys that cut something out of the screen.
const SNIP: &[u16] = if cfg!(target_os = "macos") {
    &[0xE3, 0xE1, 0x21]
} else if cfg!(target_os = "windows") {
    &[0xE3, 0xE1, 0x16]
} else {
    &[0x46]
};

fn arg(step: &DeckStep, name: &str) -> String {
    step.args
        .get(name)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned()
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
        let outcome = self
            .run_steps(&button.id, steps, button.script_allowed, &mut cancel_rx)
            .await;
        {
            let mut active = self.running.lock().unwrap_or_else(|e| e.into_inner());
            active.remove(button_id);
        }
        outcome
    }

    /// Runs steps one after the other until one fails or `stop` says true. `id` is only for the
    /// report.
    pub async fn run_steps(
        &self,
        id: &str,
        steps: &[DeckStep],
        scripts: bool,
        stop: &mut watch::Receiver<bool>,
    ) -> DeckRunOutcome {
        for (idx, step) in steps.iter().enumerate() {
            if *stop.borrow() {
                return DeckRunOutcome::Cancelled;
            }
            match self.exec_step(scripts, step, stop).await {
                Ok(true) => {}
                Ok(false) => return DeckRunOutcome::Cancelled,
                Err(reason) => {
                    return DeckRunOutcome::Failed(DeckStepFailure {
                        button_id: id.to_owned(),
                        step_index: idx,
                        kind: step.kind.clone(),
                        reason,
                    })
                }
            }
        }
        DeckRunOutcome::Completed
    }

    /// The system's own calls can take a moment. They never hold up anything else.
    async fn on_thread(
        &self,
        work: impl FnOnce(&dyn DeckActionHost) -> Result<(), String> + Send + 'static,
    ) -> Result<bool, String> {
        let host = Arc::clone(&self.host);
        tokio::task::spawn_blocking(move || work(host.as_ref()))
            .await
            .unwrap_or_else(|_| Err("That did not work.".to_owned()))
            .map(|()| true)
    }

    async fn exec_step(
        &self,
        scripts: bool,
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
                if let "pause" | "resume" = k_str {
                    // There is only one key for both, so it is pressed when it is needed.
                    let host = Arc::clone(&self.host);
                    let plays = tokio::task::spawn_blocking(move || host.plays())
                        .await
                        .unwrap_or(false);
                    if plays == (k_str == "pause") {
                        let mut sink = self.input.lock().unwrap_or_else(|e| e.into_inner());
                        sink.media(MediaKey::Play);
                    }
                    return Ok(true);
                }
                let mk = parse_media_key(k_str)?;
                let mut sink = self.input.lock().unwrap_or_else(|e| e.into_inner());
                sink.media(mk);
                Ok(true)
            }
            "volume" => {
                let to = step.args.get("to").and_then(|v| v.as_f64());
                let by = step.args.get("by").and_then(|v| v.as_f64());
                self.on_thread(move |h| match (to, by) {
                    (Some(to), _) => h.set_volume(to),
                    (_, Some(by)) => h.adjust_volume(by),
                    _ => Err("Choose how loud.".to_owned()),
                })
                .await
            }
            "sound" => {
                let id = arg(step, "id");
                let loud = step.args.get("volume").and_then(|v| v.as_f64());
                self.on_thread(move |h| h.play_sound(&id, loud.unwrap_or(1.0)))
                    .await
            }
            "app" => {
                let (path, name) = (arg(step, "path"), arg(step, "name"));
                self.on_thread(move |h| h.open_app(Some(&path), Some(&name)))
                    .await
            }
            "website" => {
                let url = arg(step, "url");
                self.on_thread(move |h| h.open_website(&url)).await
            }
            "file" => {
                let path = arg(step, "path");
                self.on_thread(move |h| h.open_file(&path)).await
            }
            "window" => {
                let place = WindowPlace::parse(&arg(step, "place"))
                    .ok_or("Choose where the window goes.")?;
                self.on_thread(move |h| h.place_window(place)).await
            }
            "lock" => self.on_thread(|h| h.lock_screen()).await,
            "sleep" => self.on_thread(|h| h.sleep_computer()).await,
            "obs" => {
                let act = step.args.get("do").and_then(|v| v.as_str()).unwrap_or("");
                let name = step.args.get("name").and_then(|v| v.as_str());
                let parsed = ObsAction::parse(act, name)?;
                self.on_thread(move |h| h.obs_action(&parsed).map(|_| ()))
                    .await
            }
            "script" => {
                if !scripts {
                    return Err(
                        "Approve this script on your computer before running it.".to_owned()
                    );
                }
                let path = arg(step, "path");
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
                self.on_thread(move |h| h.run_script(&path, &args)).await
            }
            "yfph" if arg(step, "do") == "snip" => {
                let mut sink = self.input.lock().unwrap_or_else(|e| e.into_inner());
                for &hid in SNIP {
                    sink.key(hid, true);
                }
                for &hid in SNIP.iter().rev() {
                    sink.key(hid, false);
                }
                Ok(true)
            }
            "mixer" => {
                let name = arg(step, "name");
                let muted = step.args.get("muted").and_then(|v| v.as_bool());
                self.on_thread(move |h| h.mute_app(&name, muted.unwrap_or(true)))
                    .await
            }
            "plugin" => {
                let (id, what) = (arg(step, "plugin"), arg(step, "step"));
                let args = step.args.clone();
                self.on_thread(move |h| h.plugin(&id, &what, &args)).await
            }
            "say" => {
                let s = arg(step, "s");
                self.on_thread(move |h| h.own("say", &s)).await
            }
            "yfph" => {
                let (what, id) = (arg(step, "do"), arg(step, "id"));
                self.on_thread(move |h| h.own(&what, &id)).await
            }
            _ => Err("This version of yfph does not know that step.".to_owned()),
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

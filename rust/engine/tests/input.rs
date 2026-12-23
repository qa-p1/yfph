//! Integration and unit tests for Group C: Input (C1/C2), Apps/Shortcuts/Setup (C4),
//! and Deck/Slides (C5).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::json;
use yfph_core::error::CoreError;
use yfph_core::hub::{Hub, HubConfig, HubEvent};
use yfph_core::message::Message;
use yfph_core::model::{
    Deck, DeckButton, DeckFace, DeckPage, DeckStep, DeviceKind, JsonMap, Me, MouseButton, RoleId,
    RoleRun, SetupState,
};
use yfph_engine::apps::{FrontApp, Shortcuts};
use yfph_engine::deck::{
    dispatch_slide_action, DeckActionHost, DeckRunOutcome, DeckRunner, ObsAction, ObsState,
    WindowPlace,
};
use yfph_engine::input::{
    keymap, text, InputSink, RecordedInputEvent, RecordingInput, SharedInput,
};
use yfph_engine::session::{Session, SessionConfig};
use yfph_engine::setup::input::{InputSetup, PrivilegedRunner};
use yfph_engine::setup::vcam::VCamSetup;
use yfph_engine::setup::Setup;

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("yfph_ctrl_{label}_{nanos}_{seq}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("rust/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

struct FakePrivilegedRunner {
    allow: bool,
}

impl PrivilegedRunner for FakePrivilegedRunner {
    fn install_rule(&self, dest: &Path, content: &str) -> Result<(), CoreError> {
        if !self.allow {
            return Err(CoreError::NeedsSetup);
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|_| CoreError::NeedsSetup)?;
        }
        fs::write(dest, content).map_err(|_| CoreError::NeedsSetup)
    }

    fn remove_rule(&self, dest: &Path) -> Result<(), CoreError> {
        if !self.allow {
            return Err(CoreError::NeedsSetup);
        }
        if dest.exists() {
            fs::remove_file(dest).map_err(|_| CoreError::NeedsSetup)?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct RecordingDeckHost {
    log: Mutex<Vec<String>>,
    obs: Mutex<ObsState>,
}

impl DeckActionHost for RecordingDeckHost {
    fn set_volume(&self, to: f64) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("vol:to:{to:.2}"));
        Ok(())
    }
    fn adjust_volume(&self, by: f64) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("vol:by:{by:.2}"));
        Ok(())
    }
    fn play_sound(&self, path: &str, _volume: f64) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("sound:{path}"));
        Ok(())
    }
    fn open_app(&self, path: Option<&str>, name: Option<&str>) -> Result<(), String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("app:{:?}:{:?}", path, name));
        Ok(())
    }
    fn open_website(&self, url: &str) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("web:{url}"));
        Ok(())
    }
    fn open_file(&self, path: &str) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("file:{path}"));
        Ok(())
    }
    fn place_window(&self, place: WindowPlace) -> Result<(), String> {
        self.log.lock().unwrap().push(format!("win:{place:?}"));
        Ok(())
    }
    fn lock_screen(&self) -> Result<(), String> {
        self.log.lock().unwrap().push("lock".to_owned());
        Ok(())
    }
    fn sleep_computer(&self) -> Result<(), String> {
        self.log.lock().unwrap().push("sleep".to_owned());
        Ok(())
    }
    fn obs_action(&self, action: &ObsAction) -> Result<ObsState, String> {
        let mut st = self.obs.lock().unwrap();
        action.apply_to_state(&mut st);
        self.log.lock().unwrap().push(format!("obs:{action:?}"));
        Ok(st.clone())
    }
    fn obs_state(&self) -> ObsState {
        self.obs.lock().unwrap().clone()
    }
    fn run_script(&self, path: &str, args: &[String]) -> Result<(), String> {
        self.log
            .lock()
            .unwrap()
            .push(format!("script:{path}:{}", args.join(",")));
        Ok(())
    }
}

#[test]
fn c1_ten_moves_of_point_three_add_up_to_three() {
    let mut rec = RecordingInput::new();
    for _ in 0..10 {
        rec.move_by(0.3, -0.3);
    }
    assert_eq!(rec.total_move(), (3, -3));
}

#[test]
fn c1_every_hid_usage_has_unique_valid_mappings_on_all_three_systems() {
    let mut seen_hid = HashSet::new();
    assert!(
        keymap::HID_KEYMAP.len() >= 95,
        "expected full keyboard map covering A-Z, 0-9, punctuation, F1-F24, numpad, modifiers"
    );
    for entry in keymap::HID_KEYMAP {
        assert!(
            seen_hid.insert(entry.hid),
            "duplicate HID usage 0x{:02X}",
            entry.hid
        );
        assert_ne!(
            entry.win_vk, 0,
            "missing Windows VK for HID 0x{:02X}",
            entry.hid
        );
        assert_ne!(
            entry.linux_evdev, 0,
            "missing Linux evdev for HID 0x{:02X}",
            entry.hid
        );
        // mac_code 0x00 is valid specifically for 'A' (HID 0x04); all others are non-zero.
        if entry.hid != 0x04 {
            assert_ne!(
                entry.mac_code, 0,
                "missing macOS CGKeyCode for HID 0x{:02X}",
                entry.hid
            );
        }
    }
}

#[tokio::test]
async fn c1_closed_link_releases_shift_and_left_button_and_gates_input_on_role() {
    let pc_dir = TempDir::new("pc_c1");
    let phone_dir = TempDir::new("phone_c1");
    let rec = Arc::new(Mutex::new(RecordingInput::new()));

    let pc_session = Session::start_with_backends(
        SessionConfig {
            dir: pc_dir.0.clone(),
            me: Me {
                id: "pc-1".into(),
                name: "Desk PC".into(),
                kind: DeviceKind::Linux,
                can: vec![RoleId::Touchpad, RoleId::Keyboard],
            },
            key: None,
            port: Some(0),
            ask: false,
            announce: false,
        },
        Some(Box::new(SharedInput(Arc::clone(&rec)))),
        None,
        None,
    )
    .await
    .expect("start pc session");

    let offer = pc_session.hub().make_offer();
    let (phone_hub, mut phone_rx) = Hub::new(HubConfig {
        dir: phone_dir.0.clone(),
        me: Me {
            id: "phone-1".into(),
            name: "Pixel".into(),
            kind: DeviceKind::Android,
            can: vec![RoleId::Touchpad, RoleId::Keyboard],
        },
        key: None,
        port: Some(0),
        ask: false,
    })
    .await
    .expect("start phone hub");

    let pc_id = phone_hub.pair_link(&offer.link()).await.expect("pair");
    // Drain initial linked/state messages on phone side.
    tokio::time::sleep(Duration::from_millis(80)).await;
    while phone_rx.try_recv().is_ok() {}

    // 1. Send in.* BEFORE touchpad/keyboard role is turned on -> MUST be ignored!
    phone_hub.send(&pc_id, Message::InMove { dx: 12.0, dy: 5.0 });
    phone_hub.send(
        &pc_id,
        Message::InKey {
            code: 0xE1, // Left Shift
            down: true,
        },
    );
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(
        rec.lock().unwrap().events.is_empty(),
        "in.* without an active input role must do nothing"
    );

    // 2. Turn Keyboard + Touchpad roles On.
    phone_hub.send(
        &pc_id,
        Message::RoleState {
            role: RoleId::Touchpad,
            run: RoleRun::On,
            settings: JsonMap::new(),
            used_by: None,
            problem: None,
        },
    );
    phone_hub.send(
        &pc_id,
        Message::RoleState {
            role: RoleId::Keyboard,
            run: RoleRun::On,
            settings: JsonMap::new(),
            used_by: None,
            problem: None,
        },
    );
    tokio::time::sleep(Duration::from_millis(80)).await;

    // Hold Shift (0xE1) and Left mouse button.
    phone_hub.send(
        &pc_id,
        Message::InKey {
            code: 0xE1,
            down: true,
        },
    );
    phone_hub.send(
        &pc_id,
        Message::InButton {
            b: MouseButton::Left,
            down: true,
        },
    );
    tokio::time::sleep(Duration::from_millis(80)).await;
    {
        let guard = rec.lock().unwrap();
        assert!(guard.held_keys.contains(&0xE1));
        assert!(!guard.held_buttons.is_empty());
    }

    // 3. Drop the phone hub (simulates lost Wi-Fi / locked / killed phone) -> PC MUST release both!
    drop(phone_hub);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        {
            let guard = rec.lock().unwrap();
            if guard.held_keys.is_empty() && guard.held_buttons.is_empty() {
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "closed link did not release held Shift and Left mouse button"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    let guard = rec.lock().unwrap();
    assert!(guard.events.contains(&RecordedInputEvent::Key(0xE1, false)));
    assert!(guard
        .events
        .contains(&RecordedInputEvent::Button(MouseButton::Left, false)));
}

#[test]
fn c2_forty_characters_in_one_second_arrive_in_order_including_unicode() {
    let mut rec = RecordingInput::new();
    let sample = "Café ☕ नमस्ते مرحبا 日本語 0123456789!@#$%^&";
    assert!(sample.chars().count() >= 40);

    let start = Instant::now();
    for ch in sample.chars() {
        let mut s = String::new();
        s.push(ch);
        rec.text(&s, 0);
    }
    assert!(start.elapsed() < Duration::from_secs(1));

    let mut reconstructed = String::new();
    for ev in &rec.events {
        if let RecordedInputEvent::Text { s, back } = ev {
            text::apply_text_diff(&mut reconstructed, *back, s);
        }
    }
    assert_eq!(reconstructed, sample);
}

#[test]
fn c4_shortcuts_json_matches_schema_and_every_key_exists_in_keymap() {
    let path = repo_root().join("assets/shortcuts.json");
    let shortcuts = Shortcuts::load_file(&path).expect("load assets/shortcuts.json");
    assert_eq!(shortcuts.version, 1);
    assert!(
        shortcuts.apps.len() >= 16,
        "expected at least 16 apps in shortcuts.json"
    );

    let expected_ids = [
        "zoom",
        "teams",
        "meet",
        "discord",
        "slack",
        "chrome",
        "firefox",
        "edge",
        "safari",
        "vscode",
        "photoshop",
        "krita",
        "resolve",
        "powerpoint",
        "keynote",
        "impress",
    ];
    for id in expected_ids {
        let app = shortcuts
            .for_app(id)
            .unwrap_or_else(|| panic!("missing app '{id}' in shortcuts.json"));
        assert!(
            app.doc_url.starts_with("https://"),
            "app '{id}' missing maker help URL"
        );
        for (os_name, map) in [
            ("windows", &app.windows),
            ("macos", &app.macos),
            ("linux", &app.linux),
        ] {
            for (action, codes) in map {
                assert!(
                    !codes.is_empty(),
                    "{id}.{os_name}.{action} must have at least one HID code"
                );
                for &hid in codes {
                    assert!(
                        keymap::lookup_hid(hid).is_some(),
                        "{id}.{os_name}.{action} references unknown HID 0x{hid:02X}"
                    );
                }
            }
        }
    }

    // Google Meet inside a browser window matches `meet` by title rather than generic `chrome`.
    let resolved = shortcuts
        .for_app_and_title("chrome", "Meet - Weekly Standup - Google Chrome")
        .expect("resolve meet by title");
    assert_eq!(resolved.id, "meet");
}

#[test]
fn c4_refused_setup_reports_needed_and_undo_leaves_no_files_in_fake_root() {
    let fake_root = TempDir::new("fake_root_refused");
    let refused = InputSetup::with_fake_root(
        fake_root.0.clone(),
        Box::new(FakePrivilegedRunner { allow: false }),
    );
    assert!(matches!(refused.run(), Err(CoreError::NeedsSetup)));
    assert!(!refused.rule_path().exists());

    let fake_root2 = TempDir::new("fake_root_ok");
    let allowed = InputSetup::with_fake_root(
        fake_root2.0.clone(),
        Box::new(FakePrivilegedRunner { allow: true }),
    );
    allowed.run().expect("install udev rule in fake root");
    assert!(allowed.rule_path().exists());
    allowed.undo().expect("undo udev rule in fake root");
    assert!(
        !allowed.rule_path().exists(),
        "undo must remove the udev rule file completely"
    );

    // Also test VCamSetup fake root run + undo leaves zero files behind.
    let vcam_root = TempDir::new("vcam_fake_root");
    let vcam = VCamSetup::with_fake_root(vcam_root.0.clone());
    assert_eq!(vcam.state(), SetupState::Needed);
    vcam.run().expect("vcam run in fake root");
    assert_eq!(vcam.state(), SetupState::Ok);
    vcam.undo().expect("vcam undo in fake root");
    assert!(!vcam_root.0.join("etc/modprobe.d/yfph-vcam.conf").exists());
    assert!(!vcam_root
        .0
        .join("etc/modules-load.d/yfph-vcam.conf")
        .exists());
}

fn make_deck_button(id: &str, tap: Vec<DeckStep>, script_allowed: bool) -> DeckButton {
    DeckButton {
        id: id.to_owned(),
        label: id.to_owned(),
        icon: "bolt".to_owned(),
        picture: None,
        color: "cobalt".to_owned(),
        alt: None,
        tap,
        hold: Vec::new(),
        folder: None,
        slider: false,
        script_allowed,
    }
}

fn step(kind: &str, args: serde_json::Value) -> DeckStep {
    let map: JsonMap = serde_json::from_value(args).expect("args map");
    DeckStep {
        kind: kind.to_owned(),
        args: map,
    }
}

#[tokio::test]
async fn c5_keys_wait_text_runs_in_order_and_second_press_cancels() {
    let rec = Arc::new(Mutex::new(RecordingInput::new()));
    let host = Arc::new(RecordingDeckHost::default());

    let btn = make_deck_button(
        "macro-1",
        vec![
            step("keys", json!({"codes": [0xE0, 0x06]})), // Ctrl + C
            step("wait", json!({"ms": 300})),
            step("text", json!({"s": "done!"})),
        ],
        false,
    );
    let deck = Deck {
        rev: 1,
        follow_app: true,
        pages: vec![DeckPage {
            id: "p1".into(),
            name: "Main".into(),
            app: None,
            buttons: vec![btn],
        }],
    };
    let runner = Arc::new(DeckRunner::new(
        deck,
        Arc::new(Mutex::new(Box::new(SharedInput(Arc::clone(&rec))))),
        host,
    ));

    // 1. Full run: keys, wait 300 ms, text in exact order & timing.
    let t0 = Instant::now();
    let outcome = runner.run("macro-1", false).await;
    let elapsed = t0.elapsed();
    assert_eq!(outcome, DeckRunOutcome::Completed);
    assert!(
        elapsed >= Duration::from_millis(270),
        "wait 300ms finished too early: {elapsed:?}"
    );
    {
        let evs = &rec.lock().unwrap().events;
        assert_eq!(
            evs,
            &vec![
                RecordedInputEvent::Key(0xE0, true),
                RecordedInputEvent::Key(0x06, true),
                RecordedInputEvent::Key(0x06, false),
                RecordedInputEvent::Key(0xE0, false),
                RecordedInputEvent::Text {
                    s: "done!".to_owned(),
                    back: 0
                },
            ]
        );
    }

    // 2. Second press while waiting cancels before `text` runs!
    rec.lock().unwrap().events.clear();
    let r1 = Arc::clone(&runner);
    let task = tokio::spawn(async move { r1.run("macro-1", false).await });
    tokio::time::sleep(Duration::from_millis(60)).await;
    let cancel_res = runner.run("macro-1", false).await;
    assert_eq!(cancel_res, DeckRunOutcome::Cancelled);
    let first_res = task.await.expect("join");
    assert_eq!(first_res, DeckRunOutcome::Cancelled);
    {
        let evs = &rec.lock().unwrap().events;
        assert!(
            !evs.iter()
                .any(|e| matches!(e, RecordedInputEvent::Text { .. })),
            "cancelled macro must not run trailing text step"
        );
    }
}

#[tokio::test]
async fn c5_old_rev_refused_phone_cannot_allow_script_and_path_change_clears_approval() {
    let rec = Arc::new(Mutex::new(RecordingInput::new()));
    let host = Arc::new(RecordingDeckHost::default());

    let script_btn = make_deck_button(
        "run-sh",
        vec![step("script", json!({"path": "/usr/bin/true", "args": []}))],
        false,
    );
    let initial = Deck {
        rev: 5,
        follow_app: true,
        pages: vec![DeckPage {
            id: "p1".into(),
            name: "Main".into(),
            app: None,
            buttons: vec![script_btn],
        }],
    };
    let runner = DeckRunner::new(
        initial.clone(),
        Arc::new(Mutex::new(Box::new(SharedInput(Arc::clone(&rec))))),
        host,
    );

    // 1. Stale rev (4 < 5) is refused and authoritative deck is returned.
    let mut stale = initial.clone();
    stale.rev = 4;
    let err_deck = runner
        .apply_put(stale, true)
        .expect_err("stale rev must be refused");
    assert_eq!(err_deck.rev, 5);

    // 2. Phone attempts to set script_allowed = true -> stripped to false!
    let mut phone_attempt = initial.clone();
    phone_attempt.pages[0].buttons[0].script_allowed = true;
    let saved = runner
        .apply_put(phone_attempt, true)
        .expect("current rev accepted");
    assert_eq!(saved.rev, 6);
    assert!(
        !saved.pages[0].buttons[0].script_allowed,
        "phone deck.put must NEVER set scriptAllowed"
    );
    // Attempting to execute unapproved script fails cleanly.
    let run_res = runner.run("run-sh", false).await;
    assert!(matches!(run_res, DeckRunOutcome::Failed(_)));

    // 3. Computer approves the script -> runs cleanly!
    let mut pc_approve = saved.clone();
    pc_approve.pages[0].buttons[0].script_allowed = true;
    let approved = runner
        .apply_put(pc_approve, false)
        .expect("computer approval accepted");
    assert!(approved.pages[0].buttons[0].script_allowed);
    assert_eq!(runner.run("run-sh", false).await, DeckRunOutcome::Completed);

    // 4. Changing the script path clears script_allowed even from the computer!
    let mut path_changed = approved.clone();
    path_changed.pages[0].buttons[0].tap[0]
        .args
        .insert("path".to_owned(), json!("/tmp/other.sh"));
    let cleared = runner
        .apply_put(path_changed, false)
        .expect("path change accepted");
    assert!(
        !cleared.pages[0].buttons[0].script_allowed,
        "changing script path must clear scriptAllowed"
    );
}

#[tokio::test]
async fn c5_two_state_sync_and_slides_front_app_shortcuts() {
    let rec = Arc::new(Mutex::new(RecordingInput::new()));
    let host = Arc::new(RecordingDeckHost::default());

    let mut obs_btn =
        make_deck_button("go-live", vec![step("obs", json!({"do": "stream"}))], false);
    obs_btn.alt = Some(DeckFace {
        label: "Live".into(),
        icon: "broadcast".into(),
        picture: None,
        color: "brick".into(),
    });
    let mut scene_btn = make_deck_button(
        "scene-cam",
        vec![step("obs", json!({"do": "scene", "name": "Camera"}))],
        false,
    );
    scene_btn.alt = Some(DeckFace {
        label: "Camera ON".into(),
        icon: "videoCamera".into(),
        picture: None,
        color: "pine".into(),
    });
    let deck = Deck {
        rev: 1,
        follow_app: true,
        pages: vec![DeckPage {
            id: "p1".into(),
            name: "Stream".into(),
            app: None,
            buttons: vec![obs_btn.clone(), scene_btn.clone()],
        }],
    };
    let runner = DeckRunner::new(
        deck,
        Arc::new(Mutex::new(Box::new(SharedInput(Arc::clone(&rec))))),
        Arc::clone(&host) as Arc<dyn DeckActionHost>,
    );

    assert!(!runner.button_alt_active(&obs_btn, false, &host.obs_state()));
    assert_eq!(
        runner.run("go-live", false).await,
        DeckRunOutcome::Completed
    );
    assert!(runner.button_alt_active(&obs_btn, false, &host.obs_state()));

    assert_eq!(
        runner.run("scene-cam", false).await,
        DeckRunOutcome::Completed
    );
    assert!(runner.button_alt_active(&scene_btn, false, &host.obs_state()));

    // Slides dispatcher uses front app shortcuts (`powerpoint`).
    let shortcuts =
        Shortcuts::load_file(&repo_root().join("assets/shortcuts.json")).expect("shortcuts");
    let front = FrontApp {
        id: "powerpnt".into(),
        name: "PowerPoint".into(),
        title: "Deck.pptx - PowerPoint".into(),
    };
    let mut sink = RecordingInput::new();
    for act in ["next", "back", "black", "white", "start", "end"] {
        assert!(dispatch_slide_action(
            act,
            Some(&front),
            &shortcuts,
            &mut sink
        ));
    }
    assert!(sink.events.len() >= 12);
    assert!(sink.held_keys.is_empty());

    // Keep HubEvent referenced cleanly for link test symmetry.
    let _ = std::any::type_name::<HubEvent>();
}

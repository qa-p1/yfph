use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use yfph_core::message::{Command, Message};
use yfph_core::model::{
    AppFailure, ComputerInfo, CoreEvent, CoreState, Deck, Device, DeviceKind, FailureCode,
    FoundDevice, LinkStatus, Me, PairOffer, RoleId, RoleRun, RoleStatus, SetupItem, SetupState,
};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("test")
        .join("fixtures")
}

fn list_fixtures(prefix: &str) -> Vec<PathBuf> {
    let dir = fixtures_dir();
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
        .map(|entry| entry.expect("dir entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(".json"))
        })
        .collect();
    files.sort();
    files
}

#[test]
fn all_message_fixtures_roundtrip() {
    let files = list_fixtures("msg_");
    assert_eq!(files.len(), 32, "expected 32 message fixtures");

    for path in files {
        let raw = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let expected: Value = serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()));

        let msg: Message = serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("failed to decode Message from {}: {e}", path.display()));
        assert!(
            !matches!(msg, Message::Unknown { .. }),
            "fixture {} decoded as Message::Unknown",
            path.display()
        );

        let actual = serde_json::to_value(&msg)
            .unwrap_or_else(|e| panic!("failed to encode Message for {}: {e}", path.display()));
        assert_eq!(
            actual,
            expected,
            "roundtrip mismatch for {}",
            path.display()
        );
    }
}

#[test]
fn all_command_fixtures_roundtrip() {
    let files = list_fixtures("cmd_");
    assert_eq!(files.len(), 23, "expected 23 command fixtures");

    for path in files {
        let raw = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let expected: Value = serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", path.display()));

        let cmd: Command = serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("failed to decode Command from {}: {e}", path.display()));
        assert!(
            !matches!(cmd, Command::Unknown { .. }),
            "fixture {} decoded as Command::Unknown",
            path.display()
        );

        let actual = serde_json::to_value(&cmd)
            .unwrap_or_else(|e| panic!("failed to encode Command for {}: {e}", path.display()));
        assert_eq!(
            actual,
            expected,
            "roundtrip mismatch for {}",
            path.display()
        );
    }
}

#[test]
fn unknown_message_tag_and_extra_fields() {
    let raw = json!({ "t": "future.feature", "extra": 123, "nested": { "ok": true } });
    let msg: Message = serde_json::from_value(raw.clone()).expect("decode unknown message");
    match &msg {
        Message::Unknown { tag, payload } => {
            assert_eq!(tag, "future.feature");
            assert_eq!(payload.get("extra"), Some(&json!(123)));
        }
        other => panic!("expected Message::Unknown, got {other:?}"),
    }
    assert_eq!(msg.tag(), "future.feature");
    assert_eq!(serde_json::to_value(&msg).expect("re-encode unknown"), raw);

    let ping: Message = serde_json::from_value(json!({
        "t": "ping",
        "n": 7,
        "extra_future": true,
        "another": [1, 2, 3]
    }))
    .expect("decode ping with extra fields");
    assert_eq!(ping, Message::Ping { n: 7 });

    let ring: Message = serde_json::from_value(json!({
        "t": "ring",
        "extra_future": "ignored"
    }))
    .expect("decode unit message with extra fields");
    assert_eq!(ring, Message::Ring);
}

#[test]
fn unknown_command_tag_and_extra_fields() {
    let raw = json!({ "t": "future.cmd", "x": 1 });
    let cmd: Command = serde_json::from_value(raw.clone()).expect("decode unknown command");
    match &cmd {
        Command::Unknown { tag, payload } => {
            assert_eq!(tag, "future.cmd");
            assert_eq!(payload.get("x"), Some(&json!(1)));
        }
        other => panic!("expected Command::Unknown, got {other:?}"),
    }
    assert_eq!(cmd.tag(), "future.cmd");
    assert_eq!(serde_json::to_value(&cmd).expect("re-encode unknown"), raw);

    let use_cmd: Command = serde_json::from_value(json!({
        "t": "device.use",
        "id": "pc-1",
        "extra": "ignored"
    }))
    .expect("decode device.use with extra fields");
    assert_eq!(use_cmd, Command::UseDevice { id: "pc-1".into() });

    let quit_cmd: Command = serde_json::from_value(json!({
        "t": "quit",
        "extra": 42
    }))
    .expect("decode unit command with extra fields");
    assert_eq!(quit_cmd, Command::Quit);
}

#[test]
fn core_state_and_events_roundtrip() {
    let mut cam_settings = serde_json::Map::new();
    cam_settings.insert("res".into(), json!(1080));

    let mut phone_roles = BTreeMap::new();
    phone_roles.insert(
        RoleId::Camera,
        RoleStatus {
            run: RoleRun::On,
            settings: cam_settings,
            used_by: Some("Zoom".into()),
            problem: None,
        },
    );
    let mut roles = BTreeMap::new();
    roles.insert("phone-1".to_owned(), phone_roles);

    let state = CoreState {
        settings: Default::default(),
        me: Device {
            id: "phone-1".into(),
            name: "My phone".into(),
            kind: DeviceKind::Android,
            link: LinkStatus::Connected,
            active: true,
            battery: Some(92),
            charging: true,
            hot: false,
            ping_ms: None,
            via: None,
            can: vec![RoleId::Camera, RoleId::Mic],
            last_seen: None,
        },
        devices: vec![Device {
            id: "pc-1".into(),
            name: "Desk PC".into(),
            kind: DeviceKind::Windows,
            link: LinkStatus::Connected,
            active: true,
            battery: None,
            charging: false,
            hot: false,
            ping_ms: Some(18),
            via: Some("USB".into()),
            can: Vec::new(),
            last_seen: Some("2026-12-22T12:00:00.000Z".into()),
        }],
        found: vec![FoundDevice {
            id: "pc-2".into(),
            name: "MacBook".into(),
            kind: DeviceKind::Macos,
            addresses: vec!["192.168.1.20".into()],
            port: 47110,
            session: Some("sess99".into()),
        }],
        offer: Some(PairOffer {
            link: "https://qa-p1.github.io/yfph/#p=abc".into(),
            code: "482917".into(),
            expires: "2026-12-22T12:05:00.000Z".into(),
        }),
        roles,
        deck: Deck::default(),
        presets: Vec::new(),
        running_preset: Some("meeting".into()),
        computer: Some(ComputerInfo {
            front_app: Some("us.zoom.xos".into()),
            front_app_name: Some("Zoom".into()),
            volume: 0.64,
            muted: false,
        }),
        setup: vec![SetupItem {
            id: "camera".into(),
            state: SetupState::Ok,
            title: "Virtual camera".into(),
            why: "Lets call apps see yfph Camera.".into(),
        }],
        problem: Some(AppFailure::of(FailureCode::TooHot)),
    };

    let encoded = serde_json::to_value(&state).expect("encode CoreState");
    let decoded: CoreState = serde_json::from_value(encoded.clone()).expect("decode CoreState");
    assert_eq!(decoded, state);

    // Optional None fields must be omitted, matching Dart toJson.
    assert!(encoded["me"].get("ping_ms").is_none());
    assert!(encoded["me"].get("via").is_none());
    assert!(encoded["me"].get("last_seen").is_none());
    assert!(encoded["devices"][0].get("battery").is_none());
    assert!(encoded["problem"].get("fix").is_none());

    // Me roundtrip.
    let me = Me {
        id: "pc-1".into(),
        name: "Desk PC".into(),
        kind: DeviceKind::Linux,
        can: vec![RoleId::Camera, RoleId::PcSound],
    };
    let me_val = serde_json::to_value(&me).expect("encode Me");
    let me_back: Me = serde_json::from_value(me_val).expect("decode Me");
    assert_eq!(me_back, me);

    // CoreEvent roundtrips (all 4 variants).
    let events = vec![
        CoreEvent::Toast {
            code: "link_lost".into(),
            message: Some("Connection lost.".into()),
        },
        CoreEvent::RingRequest {
            from: "pc-1".into(),
        },
        CoreEvent::KeyframeNeeded { s: "cam".into() },
        CoreEvent::RtcSignal {
            device_id: "phone-1".into(),
            msg: Message::RtcOffer {
                s: "cam".into(),
                sdp: "v=0\r\n".into(),
            },
        },
    ];
    for event in events {
        let val = serde_json::to_value(&event).expect("encode CoreEvent");
        let back: CoreEvent = serde_json::from_value(val).expect("decode CoreEvent");
        assert_eq!(back, event);
    }

    // Unknown failure code falls back to FailureCode::Unknown.
    let unknown_failure: AppFailure = serde_json::from_value(json!({
        "code": "some_future_error",
        "message": "Something new happened."
    }))
    .expect("decode unknown failure code");
    assert_eq!(unknown_failure.code, FailureCode::Unknown);
}

#[test]
fn forward_compat_and_optional_field_omission() {
    // Unknown role id in hello.can is ignored instead of failing decode.
    let hello: Message = serde_json::from_value(json!({
        "t": "hello",
        "v": 1,
        "id": "phone-2",
        "name": "Future phone",
        "kind": "ios",
        "app": "2.0.0",
        "can": ["camera", "future_hologram", "pc_sound"]
    }))
    .expect("decode hello with unknown capability");
    match hello {
        Message::Hello { can, .. } => assert_eq!(can, vec![RoleId::Camera, RoleId::PcSound]),
        other => panic!("expected Hello, got {other:?}"),
    }

    // Missing tag decodes cleanly into Unknown without erroring.
    let no_tag_msg: Message =
        serde_json::from_value(json!({ "a": 1 })).expect("decode tagless message");
    assert!(matches!(no_tag_msg, Message::Unknown { ref tag, .. } if tag.is_empty()));

    let no_tag_cmd: Command =
        serde_json::from_value(json!({ "a": 1 })).expect("decode tagless command");
    assert!(matches!(no_tag_cmd, Command::Unknown { ref tag, .. } if tag.is_empty()));

    // Manually constructed Unknown re-inserts "t" when serialized.
    let mut payload = serde_json::Map::new();
    payload.insert("k".into(), json!("v"));
    let manual = Message::Unknown {
        tag: "custom.v2".into(),
        payload,
    };
    assert_eq!(
        serde_json::to_value(&manual).expect("serialize manual unknown"),
        json!({ "t": "custom.v2", "k": "v" })
    );

    // Optional fields on messages omit keys when None.
    let role_state = Message::RoleState {
        role: RoleId::Mic,
        run: RoleRun::Off,
        settings: serde_json::Map::new(),
        used_by: None,
        problem: None,
    };
    let rs_val = serde_json::to_value(&role_state).expect("encode RoleState");
    assert_eq!(
        rs_val,
        json!({ "t": "role.state", "role": "mic", "run": "off", "settings": {} })
    );

    let phone = Message::Phone {
        battery: None,
        charging: false,
        hot: false,
        cable: false,
    };
    assert_eq!(
        serde_json::to_value(&phone).expect("encode Phone"),
        json!({ "t": "phone", "charging": false, "hot": false, "cable": false })
    );

    let ice = Message::RtcIce {
        s: "cam".into(),
        c: "cand".into(),
        mid: None,
        line: None,
    };
    assert_eq!(
        serde_json::to_value(&ice).expect("encode RtcIce"),
        json!({ "t": "rtc.ice", "s": "cam", "c": "cand" })
    );

    let toast_no_msg = CoreEvent::Toast {
        code: "link_lost".into(),
        message: None,
    };
    assert_eq!(
        serde_json::to_value(&toast_no_msg).expect("encode Toast"),
        json!({ "t": "toast", "code": "link_lost" })
    );
}

#[test]
fn enum_wire_names_match_spec() {
    let roles = [
        (RoleId::Camera, "camera"),
        (RoleId::Mic, "mic"),
        (RoleId::Touchpad, "touchpad"),
        (RoleId::Keyboard, "keyboard"),
        (RoleId::Media, "media"),
        (RoleId::Deck, "deck"),
        (RoleId::Slides, "slides"),
        (RoleId::Gamepad, "gamepad"),
        (RoleId::PcSound, "pc_sound"),
        (RoleId::PhoneSound, "phone_sound"),
        (RoleId::PhoneScreen, "phone_screen"),
        (RoleId::Party, "party"),
        (RoleId::Screen, "screen"),
        (RoleId::Remote, "remote"),
        (RoleId::Stream, "stream"),
        (RoleId::Draw, "draw"),
        (RoleId::Wall, "wall"),
        (RoleId::Watch, "watch"),
        (RoleId::Scan, "scan"),
        (RoleId::Shoot, "shoot"),
        (RoleId::Avatar, "avatar"),
        (RoleId::Dictate, "dictate"),
        (RoleId::Pads, "pads"),
        (RoleId::Access, "access"),
    ];
    for (role, wire) in roles {
        assert_eq!(serde_json::to_value(role).expect("ser role"), json!(wire));
        assert_eq!(
            serde_json::from_value::<RoleId>(json!(wire)).expect("de role"),
            role
        );
    }

    let failures = [
        (FailureCode::WrongCode, "wrong_code"),
        (FailureCode::OldCode, "old_code"),
        (FailureCode::NotOurs, "not_ours"),
        (FailureCode::NotFound, "not_found"),
        (FailureCode::Refused, "refused"),
        (FailureCode::LinkLost, "link_lost"),
        (FailureCode::NoPermission, "no_permission"),
        (FailureCode::InUse, "in_use"),
        (FailureCode::NotSupported, "not_supported"),
        (FailureCode::NeedsSetup, "needs_setup"),
        (FailureCode::TooHot, "too_hot"),
        (FailureCode::EngineDown, "engine_down"),
        (FailureCode::Unknown, "unknown"),
    ];
    for (code, wire) in failures {
        assert_eq!(serde_json::to_value(code).expect("ser code"), json!(wire));
        assert_eq!(
            serde_json::from_value::<FailureCode>(json!(wire)).expect("de code"),
            code
        );
    }
}

#[test]
fn everyone_starts_with_a_deck_and_presets() {
    use yfph_core::model::{built_in_deck, built_in_presets};
    let presets = built_in_presets();
    assert!(presets.len() >= 7 && presets.iter().all(|p| p.built_in && !p.roles.is_empty()));
    let deck = built_in_deck(false);
    assert_eq!(deck.pages.len(), 4);
    assert_eq!(deck.pages[0].buttons.len(), 15);
    let undo = |d: &yfph_core::model::Deck| d.pages[2].buttons[0].tap[0].args["codes"][0].clone();
    assert_eq!(undo(&deck), 224);
    assert_eq!(undo(&built_in_deck(true)), 227);
}

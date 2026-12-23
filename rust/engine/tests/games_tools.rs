//! Integration tests for Groups G (Gamepad, Overlay/Slides) and K (USB cable, Stats/Power, CLI).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use yfph_core::model::{DeviceKind, Me, RoleId};
use yfph_engine::apps::power::{
    build_wol_packet, parse_mac, PowerAction, PowerScheduler, WalkAwayGuard,
};
use yfph_engine::cli::{
    resolve_name, run_cli, MatchResult, EXIT_FAILED, EXIT_NOT_RUNNING, EXIT_OK, EXIT_USAGE,
};
use yfph_engine::gamepad::keys::KeyMapPad;
use yfph_engine::gamepad::windows::XusbReport;
use yfph_engine::gamepad::{buttons, Pad, PadSession, PadState, RecordingPad};
use yfph_engine::input::RecordingInput;
use yfph_engine::ipc::IpcServer;
use yfph_engine::session::{Session, SessionConfig};
use yfph_engine::stats::StatsSampler;
use yfph_engine::usb::{is_usb_interface, CandidateLink, LinkSelector, LinkVia};

#[test]
fn g1_gamepad_drops_late_packets_timeout_releases_xbox_bits_and_keymap() {
    let t0 = Instant::now();
    let mut sess = PadSession::new(RecordingPad::new());

    // Xbox layout bitmask + XUSB report match
    let s1 = PadState {
        buttons: buttons::A | buttons::RB | buttons::START,
        lx: 20_000,
        ly: 0,
        rx: 1_000, // inside 8% dead zone (~2621) -> snaps to 0
        ry: 1_000,
        lt: 120,
        rt: 255,
    };
    assert!(sess.feed(10, s1, t0));
    let applied = sess.pad().latest();
    assert_eq!(applied.buttons, buttons::A | buttons::RB | buttons::START);
    assert_eq!(applied.rx, 0);
    assert_eq!(applied.ry, 0);
    assert!(applied.lx > 0);
    let xusb = XusbReport::from(&applied);
    assert_eq!(
        xusb.w_buttons,
        (buttons::A | buttons::RB | buttons::START) as u16
    );
    assert_eq!(xusb.b_right_trigger, 255);

    // Late packet (seq 9 < 10) is dropped cleanly
    let late = PadState {
        buttons: buttons::B,
        ..PadState::neutral()
    };
    assert!(!sess.feed(9, late, t0 + Duration::from_millis(5)));
    assert_eq!(
        sess.pad().latest().buttons,
        buttons::A | buttons::RB | buttons::START
    );

    // Packet encode/decode round-trip
    let pkt = s1.encode_packet(42);
    let (seq, decoded) = PadState::decode_packet(&pkt).expect("valid packet");
    assert_eq!(seq, 42);
    assert_eq!(decoded, s1);

    // After 500 ms with no packet, all buttons and sticks centre/release
    assert!(!sess.tick(t0 + Duration::from_millis(400)));
    assert!(sess.tick(t0 + Duration::from_millis(500)));
    assert_eq!(sess.pad().latest(), PadState::neutral());

    // KeyMapPad holds keys on press and releases on release
    let mut kpad = KeyMapPad::new(RecordingInput::default());
    kpad.set(&PadState {
        buttons: buttons::A,
        lx: 25_000,
        ..PadState::neutral()
    });
    assert!(kpad.held_keys().contains(&0x2C)); // Space
    assert!(kpad.held_keys().contains(&0x07)); // D
    kpad.set(&PadState::neutral());
    assert!(kpad.held_keys().is_empty());
}

#[test]
fn k1_usb_preferred_over_wifi_and_unplug_falls_back_under_3s() {
    let t0 = Instant::now();
    assert!(is_usb_interface(
        "usb0",
        IpAddr::V4(Ipv4Addr::new(192, 168, 42, 129))
    ));
    assert!(!is_usb_interface(
        "wlan0",
        IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20))
    ));

    let wifi = CandidateLink {
        interface: "wlan0".to_string(),
        addr: IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20)),
        port: 47110,
        via: LinkVia::Wifi,
        reachable: true,
    };
    let usb = CandidateLink {
        interface: "usb0".to_string(),
        addr: IpAddr::V4(Ipv4Addr::new(192, 168, 42, 129)),
        port: 47110,
        via: LinkVia::Usb,
        reachable: true,
    };

    let mut sel = LinkSelector::new();
    let chosen = sel
        .choose(&[wifi.clone(), usb.clone()], t0)
        .expect("chosen");
    assert_eq!(chosen.via, LinkVia::Usb);
    assert_eq!(chosen.via.display_label(), "USB");

    // Unplug cable -> falls back to Wi-Fi well inside 3 seconds
    let (next, elapsed) = sel
        .on_usb_unplugged(
            std::slice::from_ref(&wifi),
            t0,
            t0 + Duration::from_millis(180),
        )
        .expect("fallback");
    assert_eq!(next.via, LinkVia::Wifi);
    assert!(elapsed < Duration::from_secs(3));
}

#[test]
fn k3_stats_power_cancel_wol_102_bytes_and_walk_away() {
    // Stats sampler returns valid host readings
    let mut sampler = StatsSampler::new();
    let st = sampler.sample(1.0);
    assert!((0.0..=100.0).contains(&st.cpu));
    assert!((0.0..=100.0).contains(&st.memory));

    // PowerScheduler: 10s cancel window for Restart/ShutDown
    let t0 = Instant::now();
    let mut sched = PowerScheduler::new();
    sched.schedule(PowerAction::Restart, None, t0);
    assert!(sched.poll_due(t0 + Duration::from_secs(5)).is_none());
    assert!(sched.cancel());
    assert!(sched.poll_due(t0 + Duration::from_secs(15)).is_none());

    // Wake-on-LAN: exact 102 bytes (6 x 0xFF + 16 x MAC)
    let mac = parse_mac("AA:BB:CC:DD:EE:FF").expect("valid mac");
    let pkt = build_wol_packet(mac);
    assert_eq!(pkt.len(), 102);
    assert_eq!(&pkt[0..6], &[0xFF; 6]);
    for i in 0..16 {
        assert_eq!(&pkt[6 + i * 6..12 + i * 6], &mac);
    }

    // WalkAwayGuard triggers once after 20 s of weak/missing RSSI
    let mut guard = WalkAwayGuard::default();
    assert!(!guard.feed(Some(-85), t0));
    assert!(!guard.feed(Some(-88), t0 + Duration::from_secs(15)));
    assert!(guard.feed(None, t0 + Duration::from_secs(20)));
    assert!(!guard.feed(None, t0 + Duration::from_secs(25)));
}

#[tokio::test]
async fn k4_cli_commands_exit_codes_and_ambiguous_matching() {
    // Name resolver: case-insensitive + ambiguous lists both
    let names = [("p1", "Desk Cam"), ("p2", "Desk Call"), ("p3", "Night")];
    assert_eq!(
        resolve_name("night", &names),
        MatchResult::Found("p3".to_string())
    );
    assert_eq!(
        resolve_name("desk", &names),
        MatchResult::Ambiguous(vec!["Desk Cam".to_string(), "Desk Call".to_string()])
    );

    // Exit code 3 when yfph is not running
    let tmp = std::env::temp_dir().join(format!(
        "yfph_cli_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&tmp).expect("mkdir");
    let not_running = run_cli(&tmp, &["status".to_string()]).await;
    assert_eq!(not_running.code, EXIT_NOT_RUNNING);

    // Exit code 2 for wrong usage
    let bad_use = run_cli(&tmp, &["bogus".to_string()]).await;
    assert_eq!(bad_use.code, EXIT_USAGE);

    // Start real Session + IpcServer and test status, mute, preset, deck, start/stop!
    let me = Me {
        id: "pc-cli".to_string(),
        name: "CliPC".to_string(),
        kind: DeviceKind::Linux,
        can: vec![RoleId::Camera, RoleId::Mic, RoleId::Deck],
    };
    let session = Session::start(SessionConfig {
        dir: tmp.clone(),
        me,
        key: None,
        port: Some(0),
        ask: false,
        announce: false,
    })
    .await
    .expect("session");
    // Seed presets & deck buttons with an ambiguous prefix ("Desk") and unique name ("Night")
    session
        .run_command(yfph_core::message::Command::SavePresets {
            list: vec![
                yfph_core::model::Preset {
                    id: "p_cam".to_string(),
                    name: "Desk Cam".to_string(),
                    icon: "camera".to_string(),
                    color: "cobalt".to_string(),
                    built_in: false,
                    roles: vec![],
                    nfc: None,
                },
                yfph_core::model::Preset {
                    id: "p_call".to_string(),
                    name: "Desk Call".to_string(),
                    icon: "mic".to_string(),
                    color: "pine".to_string(),
                    built_in: false,
                    roles: vec![],
                    nfc: None,
                },
                yfph_core::model::Preset {
                    id: "p_night".to_string(),
                    name: "Night".to_string(),
                    icon: "moon".to_string(),
                    color: "night".to_string(),
                    built_in: false,
                    roles: vec![],
                    nfc: None,
                },
            ],
        })
        .await
        .expect("save presets");
    session
        .run_command(yfph_core::message::Command::SaveDeck {
            deck: yfph_core::model::Deck {
                rev: 1,
                follow_app: true,
                pages: vec![yfph_core::model::DeckPage {
                    id: "main".to_string(),
                    name: "Main".to_string(),
                    app: None,
                    buttons: vec![yfph_core::model::DeckButton {
                        id: "b_mute".to_string(),
                        label: "Mute mic".to_string(),
                        icon: "mic".to_string(),
                        picture: None,
                        color: "brick".to_string(),
                        alt: None,
                        tap: vec![yfph_core::model::DeckStep {
                            kind: "wait".to_string(),
                            args: serde_json::Map::new(),
                        }],
                        hold: vec![],
                        folder: None,
                        slider: false,
                        script_allowed: false,
                    }],
                }],
            },
        })
        .await
        .expect("save deck");

    let mut ipc = IpcServer::start(tmp.clone(), session.clone(), None)
        .await
        .expect("ipc");

    let st = run_cli(&tmp, &["status".to_string(), "--json".to_string()]).await;
    assert_eq!(st.code, EXIT_OK);
    assert!(st.stdout.contains("CliPC"));

    let m = run_cli(&tmp, &["mute".to_string(), "--on".to_string()]).await;
    assert_eq!(m.code, EXIT_OK);
    assert_eq!(m.stdout, "muted");

    let p_ok = run_cli(&tmp, &["preset".to_string(), "NIGHT".to_string()]).await;
    assert_eq!(p_ok.code, EXIT_OK);

    let p_amb = run_cli(&tmp, &["preset".to_string(), "desk".to_string()]).await;
    assert_eq!(p_amb.code, EXIT_FAILED);
    assert!(p_amb.stderr.contains("Desk Cam") && p_amb.stderr.contains("Desk Call"));

    let d_ok = run_cli(&tmp, &["deck".to_string(), "mute mic".to_string()]).await;
    assert_eq!(d_ok.code, EXIT_OK);

    let s_ok = run_cli(&tmp, &["start".to_string(), "camera".to_string()]).await;
    assert_eq!(s_ok.code, EXIT_OK);
    let stop_ok = run_cli(&tmp, &["stop".to_string(), "camera".to_string()]).await;
    assert_eq!(stop_ok.code, EXIT_OK);

    ipc.stop();
    let _ = std::fs::remove_dir_all(&tmp);
}

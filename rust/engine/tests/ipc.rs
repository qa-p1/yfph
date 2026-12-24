use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::process::Command as ProcessCommand;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use yfph_core::hub::{Hub, HubConfig, HubEvent};
use yfph_core::message::{Command, Message};
use yfph_core::model::{CoreState, DeviceKind, Me, RoleId, RoleRun};
use yfph_core::offer::Offer;
use yfph_engine::ipc::{
    read_ipc_frame, write_ipc_frame, EngineInfo, IpcServer, ENGINE_JSON_FILE, IPC_KIND_JSON,
    IPC_KIND_PREVIEW,
};
use yfph_engine::session::{PreviewFrame, Session, SessionConfig};

static SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("yfph_ipc_{label}_{nanos}_{seq}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn start_engine(
    dir: &TempDir,
    orphan: Option<Duration>,
) -> (std::sync::Arc<Session>, IpcServer) {
    let session = Session::start(SessionConfig {
        dir: dir.0.clone(),
        me: Me {
            id: "pc-1".into(),
            name: "Desk PC".into(),
            kind: DeviceKind::Linux,
            can: vec![RoleId::Camera, RoleId::Mic, RoleId::Touchpad],
        },
        key: None,
        port: Some(0),
        ask: false,
        announce: false,
    })
    .await
    .expect("start session");

    let ipc = IpcServer::start(dir.0.clone(), session.clone(), orphan)
        .await
        .expect("start ipc");
    (session, ipc)
}

async fn auth_client(port: u16, token: &str) -> (TcpStream, CoreState) {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect ipc");
    let auth = serde_json::to_vec(&json!({ "token": token })).expect("auth json");
    write_ipc_frame(&mut stream, IPC_KIND_JSON, &auth)
        .await
        .expect("send auth");

    let (kind, body) = tokio::time::timeout(Duration::from_secs(2), read_ipc_frame(&mut stream))
        .await
        .expect("timeout reading initial state")
        .expect("read initial state");
    assert_eq!(kind, IPC_KIND_JSON);
    let val: Value = serde_json::from_slice(&body).expect("parse initial state");
    let state: CoreState =
        serde_json::from_value(val["state"].clone()).expect("decode initial CoreState");
    (stream, state)
}

async fn send_cmd(stream: &mut TcpStream, id: u64, cmd: &Command) {
    let req = serde_json::to_vec(&json!({ "id": id, "cmd": cmd })).expect("encode cmd");
    write_ipc_frame(stream, IPC_KIND_JSON, &req)
        .await
        .expect("write cmd");
}

async fn wait_state<F>(stream: &mut TcpStream, timeout: Duration, mut pred: F) -> CoreState
where
    F: FnMut(&CoreState) -> bool,
{
    tokio::time::timeout(timeout, async {
        loop {
            let (kind, body) = read_ipc_frame(stream).await.expect("read ipc frame");
            if kind != IPC_KIND_JSON {
                continue;
            }
            let val: Value = serde_json::from_slice(&body).expect("json");
            if let Some(state_val) = val.get("state") {
                let state: CoreState =
                    serde_json::from_value(state_val.clone()).expect("CoreState");
                if pred(&state) {
                    return state;
                }
            }
        }
    })
    .await
    .expect("timed out waiting for expected CoreState")
}

async fn make_phone_hub(dir: &TempDir, id: &str, name: &str) -> (Hub, mpsc::Receiver<HubEvent>) {
    Hub::new(HubConfig {
        dir: dir.0.clone(),
        me: Me {
            id: id.into(),
            name: name.into(),
            kind: DeviceKind::Android,
            can: vec![RoleId::Camera, RoleId::Mic],
        },
        key: None,
        port: Some(0),
        ask: false,
    })
    .await
    .expect("phone hub")
}

async fn pair_phone_to_session(session: &Session, phone: &Hub) {
    let port = session.local_port();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let offer = Offer::new(
        session.hub().identity().me(),
        session.hub().identity().public(),
        vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        port,
        now,
    );
    session.hub().set_offer(offer.clone());
    phone
        .pair_link(&offer.link())
        .await
        .expect("pair phone to session");
}

#[tokio::test]
async fn client_without_token_is_cut_off_and_engine_json_is_owner_only() {
    let dir = TempDir::new("auth");
    let (_session, mut ipc) = start_engine(&dir, None).await;

    let engine_json_path = dir.0.join(ENGINE_JSON_FILE);
    assert!(engine_json_path.exists());
    let disk_info: EngineInfo =
        serde_json::from_str(&fs::read_to_string(&engine_json_path).expect("read engine.json"))
            .expect("parse engine.json");
    assert_eq!(&disk_info, ipc.info());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&engine_json_path)
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }

    // Wrong token -> cut off immediately without receiving any state.
    let mut bad_client = TcpStream::connect(("127.0.0.1", ipc.info().port))
        .await
        .expect("connect");
    let wrong = serde_json::to_vec(&json!({ "token": "wrong-token" })).expect("json");
    write_ipc_frame(&mut bad_client, IPC_KIND_JSON, &wrong)
        .await
        .expect("write wrong token");
    let read_res = tokio::time::timeout(Duration::from_secs(1), read_ipc_frame(&mut bad_client))
        .await
        .expect("must close quickly");
    assert!(read_res.is_err(), "unauthenticated client must be cut off");

    // Non-token first frame -> cut off immediately.
    let mut no_token = TcpStream::connect(("127.0.0.1", ipc.info().port))
        .await
        .expect("connect");
    let cmd_frame =
        serde_json::to_vec(&json!({ "id": 1, "cmd": { "t": "pair.show" } })).expect("json");
    write_ipc_frame(&mut no_token, IPC_KIND_JSON, &cmd_frame)
        .await
        .expect("write");
    let read_res2 = tokio::time::timeout(Duration::from_secs(1), read_ipc_frame(&mut no_token))
        .await
        .expect("must close quickly");
    assert!(read_res2.is_err(), "client without token must be cut off");

    ipc.stop();
    assert!(
        !engine_json_path.exists(),
        "engine.json must be removed on stop"
    );
}

#[tokio::test]
async fn two_clients_both_get_state_within_200ms_and_watch_levels_and_preview() {
    let dir = TempDir::new("two_clients");
    let (session, mut ipc) = start_engine(&dir, None).await;
    let port = ipc.info().port;
    let token = ipc.info().token.clone();

    let (mut c1, init1) = auth_client(port, &token).await;
    let (mut c2, init2) = auth_client(port, &token).await;
    assert_eq!(init1.me.id, "pc-1");
    assert_eq!(init2.me.id, "pc-1");

    // Client 1 sends SetVolume -> BOTH clients receive updated state within 200ms.
    let t0 = Instant::now();
    send_cmd(&mut c1, 1, &Command::SetVolume { v: 0.42 }).await;

    let (s1, s2) = tokio::join!(
        wait_state(&mut c1, Duration::from_millis(200), |s| {
            s.computer
                .as_ref()
                .is_some_and(|c| (c.volume - 0.42).abs() < 1e-6)
        }),
        wait_state(&mut c2, Duration::from_millis(200), |s| {
            s.computer
                .as_ref()
                .is_some_and(|c| (c.volume - 0.42).abs() < 1e-6)
        }),
    );
    assert!(t0.elapsed() <= Duration::from_millis(200));
    assert!((s1.computer.expect("c1 computer").volume - 0.42).abs() < 1e-6);
    assert!((s2.computer.expect("c2 computer").volume - 0.42).abs() < 1e-6);

    // Client 1 subscribes to preview for "phone-1" and levels for "mic".
    let watch_req = serde_json::to_vec(&json!({
        "id": 2,
        "watch": { "preview": ["phone-1"], "levels": ["mic"] }
    }))
    .expect("watch json");
    write_ipc_frame(&mut c1, IPC_KIND_JSON, &watch_req)
        .await
        .expect("send watch");

    // Wait for watch ack so subscription is active.
    let (ack_kind, ack_body) =
        tokio::time::timeout(Duration::from_secs(1), read_ipc_frame(&mut c1))
            .await
            .expect("watch ack timeout")
            .expect("watch ack");
    assert_eq!(ack_kind, IPC_KIND_JSON);
    let ack_val: Value = serde_json::from_slice(&ack_body).expect("ack json");
    assert_eq!(ack_val["id"], 2);
    assert_eq!(ack_val["ok"], true);

    // Publish a preview frame (Kind 1) and verify binary decoding.
    let rgba = vec![255, 0, 128, 255, 1, 2, 3, 4];
    session.publish_preview(PreviewFrame {
        device_id: "phone-1".into(),
        width: 2,
        height: 1,
        rgba: rgba.clone(),
    });
    let (p_kind, p_body) = tokio::time::timeout(Duration::from_secs(1), read_ipc_frame(&mut c1))
        .await
        .expect("preview timeout")
        .expect("preview frame");
    assert_eq!(p_kind, IPC_KIND_PREVIEW);
    let id_len = p_body[0] as usize;
    assert_eq!(&p_body[1..1 + id_len], b"phone-1");
    let w = u16::from_be_bytes([p_body[1 + id_len], p_body[2 + id_len]]);
    let h = u16::from_be_bytes([p_body[3 + id_len], p_body[4 + id_len]]);
    assert_eq!((w, h), (2, 1));
    assert_eq!(&p_body[5 + id_len..], rgba.as_slice());

    // Publish levels (Kind 0) and verify delivery.
    session.publish_levels(RoleId::Mic, vec![0.2, 0.8]);
    let (l_kind, l_body) = tokio::time::timeout(Duration::from_secs(1), read_ipc_frame(&mut c1))
        .await
        .expect("levels timeout")
        .expect("levels frame");
    assert_eq!(l_kind, IPC_KIND_JSON);
    let l_val: Value = serde_json::from_slice(&l_body).expect("levels json");
    assert_eq!(l_val["levels"]["role"], "mic");
    assert_eq!(l_val["levels"]["v"], json!([0.2, 0.8]));

    ipc.stop();
}

#[tokio::test]
async fn stop_all_stops_roles_across_multiple_connected_phones() {
    let pc_dir = TempDir::new("stopall_pc");
    let p1_dir = TempDir::new("stopall_p1");
    let p2_dir = TempDir::new("stopall_p2");
    let (session, mut ipc) = start_engine(&pc_dir, None).await;
    let (mut client, _) = auth_client(ipc.info().port, &ipc.info().token).await;

    let (p1, mut p1_ev) = make_phone_hub(&p1_dir, "phone-1", "Phone 1").await;
    let (p2, mut p2_ev) = make_phone_hub(&p2_dir, "phone-2", "Phone 2").await;
    pair_phone_to_session(&session, &p1).await;
    pair_phone_to_session(&session, &p2).await;

    wait_state(&mut client, Duration::from_secs(3), |s| {
        s.devices.len() == 2
    })
    .await;

    // Start camera on phone-1 and mic on phone-2.
    send_cmd(
        &mut client,
        10,
        &Command::StartRole {
            phone_id: "phone-1".into(),
            role: RoleId::Camera,
            settings: Default::default(),
        },
    )
    .await;
    send_cmd(
        &mut client,
        11,
        &Command::StartRole {
            phone_id: "phone-2".into(),
            role: RoleId::Mic,
            settings: Default::default(),
        },
    )
    .await;

    // Both phones acknowledge with RoleState(On).
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(HubEvent::Message(
                _,
                Message::RoleStart {
                    role: RoleId::Camera,
                    ..
                },
            )) = p1_ev.recv().await
            {
                break;
            }
        }
    })
    .await
    .expect("p1 receives role.start");
    p1.send(
        &"pc-1".into(),
        Message::RoleState {
            role: RoleId::Camera,
            run: RoleRun::On,
            settings: Default::default(),
            used_by: None,
            problem: None,
        },
    );

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(HubEvent::Message(
                _,
                Message::RoleStart {
                    role: RoleId::Mic, ..
                },
            )) = p2_ev.recv().await
            {
                break;
            }
        }
    })
    .await
    .expect("p2 receives role.start");
    p2.send(
        &"pc-1".into(),
        Message::RoleState {
            role: RoleId::Mic,
            run: RoleRun::On,
            settings: Default::default(),
            used_by: None,
            problem: None,
        },
    );

    wait_state(&mut client, Duration::from_secs(3), |s| {
        s.roles
            .get("phone-1")
            .and_then(|m| m.get(&RoleId::Camera))
            .is_some_and(|st| st.run == RoleRun::On)
            && s.roles
                .get("phone-2")
                .and_then(|m| m.get(&RoleId::Mic))
                .is_some_and(|st| st.run == RoleRun::On)
    })
    .await;

    // Issue StopAll -> both roles turn Off and both phones receive RoleStop.
    send_cmd(&mut client, 12, &Command::StopAll).await;

    wait_state(&mut client, Duration::from_secs(3), |s| {
        s.roles
            .get("phone-1")
            .and_then(|m| m.get(&RoleId::Camera))
            .is_some_and(|st| st.run == RoleRun::Off)
            && s.roles
                .get("phone-2")
                .and_then(|m| m.get(&RoleId::Mic))
                .is_some_and(|st| st.run == RoleRun::Off)
    })
    .await;

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(HubEvent::Message(
                _,
                Message::RoleStop {
                    role: RoleId::Camera,
                },
            )) = p1_ev.recv().await
            {
                break;
            }
        }
    })
    .await
    .expect("p1 receives role.stop");

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(HubEvent::Message(_, Message::RoleStop { role: RoleId::Mic })) =
                p2_ev.recv().await
            {
                break;
            }
        }
    })
    .await
    .expect("p2 receives role.stop");

    ipc.stop();
}

#[tokio::test]
async fn lost_link_pauses_role_and_reconnect_restores_role() {
    let pc_dir = TempDir::new("pause_pc");
    let phone_dir = TempDir::new("pause_phone");
    let (session, mut ipc) = start_engine(&pc_dir, None).await;
    let (mut client, _) = auth_client(ipc.info().port, &ipc.info().token).await;

    let (phone, mut phone_ev) = make_phone_hub(&phone_dir, "phone-1", "Pixel").await;
    pair_phone_to_session(&session, &phone).await;

    send_cmd(
        &mut client,
        1,
        &Command::StartRole {
            phone_id: "phone-1".into(),
            role: RoleId::Camera,
            settings: Default::default(),
        },
    )
    .await;

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if let Some(HubEvent::Message(
                _,
                Message::RoleStart {
                    role: RoleId::Camera,
                    ..
                },
            )) = phone_ev.recv().await
            {
                break;
            }
        }
    })
    .await
    .expect("phone receives initial role.start");

    phone.send(
        &"pc-1".into(),
        Message::RoleState {
            role: RoleId::Camera,
            run: RoleRun::On,
            settings: Default::default(),
            used_by: None,
            problem: None,
        },
    );

    wait_state(&mut client, Duration::from_secs(3), |s| {
        s.roles
            .get("phone-1")
            .and_then(|m| m.get(&RoleId::Camera))
            .is_some_and(|st| st.run == RoleRun::On)
    })
    .await;

    // Drop phone link -> engine must mark Camera role as Paused.
    drop(phone);
    wait_state(&mut client, Duration::from_secs(3), |s| {
        s.roles
            .get("phone-1")
            .and_then(|m| m.get(&RoleId::Camera))
            .is_some_and(|st| st.run == RoleRun::Paused)
    })
    .await;

    // The phone comes back and takes its camera up again by itself.
    let (phone2, _phone2_ev) = make_phone_hub(&phone_dir, "phone-1", "Pixel").await;
    phone2
        .connect(&"pc-1".into())
        .await
        .expect("phone reconnects");

    phone2.send(
        &"pc-1".into(),
        Message::RoleState {
            role: RoleId::Camera,
            run: RoleRun::On,
            settings: Default::default(),
            used_by: None,
            problem: None,
        },
    );

    wait_state(&mut client, Duration::from_secs(3), |s| {
        s.roles
            .get("phone-1")
            .and_then(|m| m.get(&RoleId::Camera))
            .is_some_and(|st| st.run == RoleRun::On)
    })
    .await;

    // This time the phone comes back without its camera: it is off, not paused for ever.
    drop(phone2);
    wait_state(&mut client, Duration::from_secs(3), |s| {
        s.roles["phone-1"][&RoleId::Camera].run == RoleRun::Paused
    })
    .await;
    let (phone3, _phone3_ev) = make_phone_hub(&phone_dir, "phone-1", "Pixel").await;
    phone3.connect(&"pc-1".into()).await.expect("again");
    wait_state(&mut client, Duration::from_secs(9), |s| {
        s.roles["phone-1"][&RoleId::Camera].run == RoleRun::Off
    })
    .await;

    ipc.stop();
}

#[tokio::test]
async fn orphan_shutdown_exits_after_last_client_disconnects() {
    let dir = TempDir::new("orphan");
    let (_session, ipc) = start_engine(&dir, Some(Duration::from_millis(150))).await;

    let (client, _) = auth_client(ipc.info().port, &ipc.info().token).await;
    drop(client);

    // Somebody who asks all the time does not keep it running.
    let at = dir.0.clone();
    let asking = tokio::spawn(async move {
        loop {
            yfph_engine::cli::run_cli(&at, &["status".to_owned()]).await;
        }
    });

    tokio::time::timeout(Duration::from_secs(2), ipc.wait_stopped())
        .await
        .expect("orphan timer must stop server after last client disconnects");
    asking.abort();
}

#[test]
fn engine_check_prints_one_line_per_ability_and_exits_zero() {
    let exe = env!("CARGO_BIN_EXE_yfph-engine");
    let out = ProcessCommand::new(exe)
        .arg("check")
        .output()
        .expect("run yfph-engine check");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    for ability in ["input:", "vcam:", "vmic:", "discovery:", "network:"] {
        assert!(
            stdout.lines().any(|line| line.starts_with(ability)),
            "missing '{ability}' line in:\n{stdout}"
        );
    }
}

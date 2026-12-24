use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use yfph_core::error::CoreError;
use yfph_core::handshake::{
    build_handshake, link_prologue, run_noise_handshake, HandshakeMode, InitFrame,
};
use yfph_core::hub::{Hub, HubConfig, HubEvent};
use yfph_core::message::Message;
use yfph_core::model::{ByeReason, DeviceKind, FailureCode, FoundDevice, Me, RoleId};
use yfph_core::offer::Offer;
use yfph_core::wire::{write_raw_frame, NoiseWriter};
use yfph_core::PROTOCOL;

static DIR_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("yfph_link_{label}_{nanos}_{seq}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_me(id: &str, name: &str, kind: DeviceKind) -> Me {
    Me {
        id: id.into(),
        name: name.into(),
        kind,
        can: vec![RoleId::Camera, RoleId::Mic, RoleId::Touchpad],
    }
}

async fn make_hub(
    dir: &TempDir,
    id: &str,
    name: &str,
    kind: DeviceKind,
) -> (Hub, mpsc::Receiver<HubEvent>) {
    Hub::new(HubConfig {
        dir: dir.0.clone(),
        me: make_me(id, name, kind),
        key: None,
        port: Some(0),
        ask: false,
    })
    .await
    .expect("create hub")
}

fn loopback_offer(pc: &Hub, port: u16, now: u64) -> Offer {
    let offer = Offer::new(
        pc.identity().me(),
        pc.identity().public(),
        vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        port,
        now,
    );
    pc.set_offer(offer.clone());
    offer
}

fn found_for(pc: &Hub, port: u16, session: &str) -> FoundDevice {
    FoundDevice {
        id: pc.identity().me().id.clone(),
        name: pc.identity().me().name.clone(),
        kind: pc.identity().me().kind,
        addresses: vec!["127.0.0.1".into()],
        port,
        session: Some(session.to_owned()),
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
}

async fn wait_event<F>(rx: &mut mpsc::Receiver<HubEvent>, mut pred: F) -> HubEvent
where
    F: FnMut(&HubEvent) -> bool,
{
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let ev = rx.recv().await.expect("event channel closed unexpectedly");
            if pred(&ev) {
                return ev;
            }
        }
    })
    .await
    .expect("timed out waiting for expected HubEvent")
}

#[tokio::test]
async fn qr_pairs_and_both_trust_each_other() {
    let pc_dir = TempDir::new("qr_pc");
    let phone_dir = TempDir::new("qr_phone");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, mut phone_ev) =
        make_hub(&phone_dir, "phone-1", "My phone", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());

    let peer_id = phone.pair_link(&offer.link()).await.expect("qr pair");
    assert_eq!(peer_id, "pc-1");

    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::OfferUsed(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "pc-1"),
    )
    .await;

    assert!(pc.trust_store().get(&"phone-1".into()).is_some());
    assert!(phone.trust_store().get(&"pc-1".into()).is_some());
    assert!(
        pc.current_offer().is_none(),
        "offer must be consumed after use"
    );
}

#[tokio::test]
async fn right_code_pairs() {
    let pc_dir = TempDir::new("code_pc");
    let phone_dir = TempDir::new("code_phone");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Windows).await;
    let (phone, mut phone_ev) = make_hub(&phone_dir, "phone-1", "Pixel", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    let found = found_for(&pc, port, &offer.session);

    let peer_id = phone
        .pair_code(&found, offer.code())
        .await
        .expect("code pair");
    assert_eq!(peer_id, "pc-1");

    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::OfferUsed(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "pc-1"),
    )
    .await;

    assert!(pc.trust_store().get(&"phone-1".into()).is_some());
    assert!(phone.trust_store().get(&"pc-1".into()).is_some());
}

#[tokio::test]
async fn wrong_code_fails_and_third_replaces_offer() {
    let pc_dir = TempDir::new("wrong_pc");
    let phone_dir = TempDir::new("wrong_phone");
    let (pc, _pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, _phone_ev) = make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Ios).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    let original_code = offer.code().to_owned();
    let original_session = offer.session.clone();
    let wrong_code = if original_code == "000000" {
        "000001"
    } else {
        "000000"
    };
    let found = found_for(&pc, port, &original_session);

    for attempt in 1..=3 {
        let err = phone
            .pair_code(&found, wrong_code)
            .await
            .expect_err("wrong code must fail");
        assert_eq!(
            err.code(),
            FailureCode::WrongCode,
            "attempt {attempt} expected WrongCode, got {err:?}"
        );
    }

    // Give the responder task a brief moment to finish recording the 3rd failure.
    let mut rotated = None;
    for _ in 0..40 {
        if let Some(cur) = pc.current_offer() {
            if cur.session != original_session && cur.code() != original_code {
                rotated = Some(cur);
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let new_offer = rotated.expect("3rd wrong code must replace the active offer");
    assert_ne!(new_offer.code(), original_code);
    assert_ne!(new_offer.session, original_session);

    // Pairing with the newly rotated offer succeeds.
    let new_found = found_for(&pc, port, &new_offer.session);
    let peer = phone
        .pair_code(&new_found, new_offer.code())
        .await
        .expect("pair with rotated offer");
    assert_eq!(peer, "pc-1");
}

#[tokio::test]
async fn offer_works_once() {
    let pc_dir = TempDir::new("once_pc");
    let p1_dir = TempDir::new("once_p1");
    let p2_dir = TempDir::new("once_p2");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (p1, _p1_ev) = make_hub(&p1_dir, "phone-1", "Phone 1", DeviceKind::Android).await;
    let (p2, _p2_ev) = make_hub(&p2_dir, "phone-2", "Phone 2", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    let link = offer.link();

    p1.pair_link(&link).await.expect("first pair succeeds");
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::OfferUsed(id) if id == "phone-1"),
    )
    .await;

    let err = p2
        .pair_link(&link)
        .await
        .expect_err("reusing offer must fail");
    assert_eq!(err.code(), FailureCode::Refused);
    assert!(pc.trust_store().get(&"phone-2".into()).is_none());
}

#[tokio::test]
async fn expired_offer_is_refused() {
    let pc_dir = TempDir::new("exp_pc");
    let phone_dir = TempDir::new("exp_phone");
    let (pc, _pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, _phone_ev) = make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    // Offer created 10 minutes ago (expired 5 minutes ago).
    let expired = loopback_offer(&pc, port, now_secs().saturating_sub(600));

    // QR path rejects with OldCode.
    let err_qr = phone
        .pair_link(&expired.link())
        .await
        .expect_err("expired QR must be refused");
    assert!(matches!(err_qr, CoreError::OldCode));

    // Code path also refuses the expired offer on the responder.
    let found = found_for(&pc, port, &expired.session);
    let err_code = phone
        .pair_code(&found, expired.code())
        .await
        .expect_err("expired code offer must be refused");
    assert_eq!(err_code.code(), FailureCode::Refused);
}

#[tokio::test]
async fn known_device_reconnects_without_offer() {
    let pc_dir = TempDir::new("reconn_pc");
    let phone_dir = TempDir::new("reconn_phone");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, mut phone_ev) = make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    phone.pair_link(&offer.link()).await.expect("initial pair");
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "pc-1"),
    )
    .await;
    assert!(pc.current_offer().is_none());

    // Drop the first phone Hub and recreate from persisted identity & trust store on disk.
    drop(phone);
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Lost(id) if id == "phone-1"),
    )
    .await;

    let (phone2, mut phone2_ev) =
        make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Android).await;
    phone2
        .connect(&"pc-1".into())
        .await
        .expect("known device must reconnect without an offer");

    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut phone2_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "pc-1"),
    )
    .await;

    phone2.send(
        &"pc-1".into(),
        Message::Toast {
            code: "reconnected".into(),
        },
    );
    let msg = wait_event(&mut pc_ev, |e| matches!(e, HubEvent::Message(..))).await;
    assert_eq!(
        msg,
        HubEvent::Message(
            "phone-1".into(),
            Message::Toast {
                code: "reconnected".into()
            }
        )
    );
}

#[tokio::test]
async fn unknown_key_in_link_mode_is_closed() {
    let pc_dir = TempDir::new("unk_pc");
    let stranger_dir = TempDir::new("unk_stranger");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (stranger, _stranger_ev) =
        make_hub(&stranger_dir, "stranger", "Stranger", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");

    // Stranger manually seeds PC's public key in its own trust store, even though PC does NOT trust stranger.
    stranger.trust_store().add(yfph_core::trust::Trusted {
        id: "pc-1".into(),
        name: "Desk PC".into(),
        kind: DeviceKind::Linux,
        public_key: pc.identity().public(),
        last_addresses: vec!["127.0.0.1".into()],
        port,
        last_seen: None,
    });

    let err = stranger
        .connect(&"pc-1".into())
        .await
        .expect_err("untrusted key in link mode must be rejected");
    assert_eq!(err.code(), FailureCode::Refused);

    // PC must never emit Linked for stranger.
    let unexpected = tokio::time::timeout(Duration::from_millis(150), pc_ev.recv()).await;
    assert!(
        unexpected.is_err(),
        "PC emitted unexpected event: {unexpected:?}"
    );
}

#[tokio::test]
async fn one_mib_message_arrives_whole() {
    let pc_dir = TempDir::new("1m_pc");
    let phone_dir = TempDir::new("1m_phone");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, mut phone_ev) = make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    phone.pair_link(&offer.link()).await.expect("pair");
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "pc-1"),
    )
    .await;

    let big_text = "x".repeat(1024 * 1024);
    phone.send(
        &"pc-1".into(),
        Message::InText {
            s: big_text.clone(),
            back: 0,
        },
    );

    let ev = wait_event(&mut pc_ev, |e| matches!(e, HubEvent::Message(..))).await;
    assert_eq!(
        ev,
        HubEvent::Message(
            "phone-1".into(),
            Message::InText {
                s: big_text,
                back: 0
            }
        )
    );
}

#[tokio::test]
async fn five_mib_message_closes_link() {
    let pc_dir = TempDir::new("5m_pc");
    let phone_dir = TempDir::new("5m_phone");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, mut phone_ev) = make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    phone.pair_link(&offer.link()).await.expect("pair");
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "pc-1"),
    )
    .await;

    // 1) Sending a 5 MiB message via Hub::send closes the link on both sides.
    let huge = "z".repeat(5 * 1024 * 1024);
    phone.send(&"pc-1".into(), Message::InText { s: huge, back: 0 });
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Lost(id) if id == "pc-1"),
    )
    .await;
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Lost(id) if id == "phone-1"),
    )
    .await;

    // 2) A malicious peer pushing >4 MiB raw chunks over Noise also causes the receiver Hub to close.
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("tcp connect");
    let init = InitFrame {
        v: PROTOCOL,
        mode: HandshakeMode::Link,
        s: String::new(),
    };
    write_raw_frame(&mut stream, &serde_json::to_vec(&init).expect("init json"))
        .await
        .expect("write init");
    let hs = build_handshake(phone.identity().private(), None, link_prologue(), true).expect("hs");
    let (transport, _) = run_noise_handshake(&mut stream, hs)
        .await
        .expect("noise link");
    let (_, write_half) = stream.into_split();
    let mut writer = NoiseWriter::new(write_half, transport);
    writer
        .write_message(&Message::Hello {
            v: PROTOCOL,
            id: "phone-1".into(),
            name: "Phone".into(),
            kind: DeviceKind::Android,
            app: "1.0.0".into(),
            can: Vec::new(),
        })
        .await
        .expect("send hello");
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;

    let raw_5m = vec![b'a'; 5 * 1024 * 1024];
    let _ = writer.write_bytes_unchecked(&raw_5m).await;
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Lost(id) if id == "phone-1"),
    )
    .await;
}

#[tokio::test]
async fn random_bytes_never_crash_listener() {
    let pc_dir = TempDir::new("rand_pc");
    let phone_dir = TempDir::new("rand_phone");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, _phone_ev) = make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");

    // Send various garbage payloads: huge length header, zero length, corrupt JSON, truncated stream.
    let payloads: &[&[u8]] = &[
        &[0xFF, 0xFF, 0xFF, 0xFF, 0xDE, 0xAD, 0xBE, 0xEF],
        &[0x00, 0x00, 0x00, 0x00],
        &[0x00, 0x00, 0x00, 0x05, b'{', b'n', b'o', b'p', b'e'],
        &[0x00, 0x00, 0x00, 0x20, 0x01, 0x02],
        &[],
    ];
    for garbage in payloads {
        let mut s = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connect");
        let _ = s.write_all(garbage).await;
        let _ = s.shutdown().await;
    }

    // Listener must still be healthy and pair normally afterwards.
    let offer = loopback_offer(&pc, port, now_secs());
    let peer = phone
        .pair_link(&offer.link())
        .await
        .expect("healthy pair after garbage");
    assert_eq!(peer, "pc-1");
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
}

#[tokio::test]
async fn forget_closes_link_and_delivers_bye_forgotten() {
    let pc_dir = TempDir::new("forget_pc");
    let phone_dir = TempDir::new("forget_phone");
    let (pc, mut pc_ev) = make_hub(&pc_dir, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, mut phone_ev) = make_hub(&phone_dir, "phone-1", "Phone", DeviceKind::Android).await;

    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    phone.pair_link(&offer.link()).await.expect("pair");
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "phone-1"),
    )
    .await;
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Linked(id) if id == "pc-1"),
    )
    .await;

    pc.forget(&"phone-1".into());
    assert!(pc.trust_store().get(&"phone-1".into()).is_none());

    let bye = wait_event(&mut phone_ev, |e| matches!(e, HubEvent::Message(..))).await;
    assert_eq!(
        bye,
        HubEvent::Message(
            "pc-1".into(),
            Message::Bye {
                why: ByeReason::Forgotten
            }
        )
    );
    wait_event(
        &mut phone_ev,
        |e| matches!(e, HubEvent::Lost(id) if id == "pc-1"),
    )
    .await;
    wait_event(
        &mut pc_ev,
        |e| matches!(e, HubEvent::Lost(id) if id == "phone-1"),
    )
    .await;

    // Reconnecting afterwards must fail because PC removed phone from its trust store.
    let err = phone
        .connect(&"pc-1".into())
        .await
        .expect_err("forgotten peer cannot reconnect");
    assert_eq!(err.code(), FailureCode::Refused);
}

#[tokio::test]
async fn the_clock_of_the_other_side_is_known() {
    let (a, b) = (TempDir::new("clock_pc"), TempDir::new("clock_phone"));
    let (pc, _pc_ev) = make_hub(&a, "pc-1", "Desk PC", DeviceKind::Linux).await;
    let (phone, _phone_ev) = make_hub(&b, "phone-1", "Phone", DeviceKind::Android).await;
    let port = pc.listen().await.expect("listen");
    let offer = loopback_offer(&pc, port, now_secs());
    let id = phone.pair_link(&offer.link()).await.expect("pair");
    assert_eq!(phone.clock_offset(&id), None);
    let begun = std::time::Instant::now();
    while begun.elapsed().as_secs() < 3 {
        phone.watch_clock(&id);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // Both sides are this process, so their clocks are the same one.
    let off = phone.clock_offset(&id).expect("known by now");
    assert!(off.abs() < 1.0, "{off}");
}

//! One keyboard for two computers: the real hotkeys and mouse of an X server, and a computer that
//! is led by another one over the network.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use yfph_core::hub::{Hub, HubConfig, HubEvent};
use yfph_core::message::Message;
use yfph_core::model::{DeviceKind, Me, MouseButton};
use yfph_core::offer::Offer;
use yfph_engine::input::{RecordedInputEvent as In, RecordingInput, SharedInput};
use yfph_engine::session::{Session, SessionConfig};

fn me(id: &str, kind: DeviceKind) -> Me {
    Me {
        id: id.into(),
        name: id.into(),
        kind,
        can: Vec::new(),
    }
}

struct Dir(std::path::PathBuf);
impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("yfph-edge-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&p).expect("dir");
        Self(p)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tell(topic: &str, v: Value) -> Message {
    let Value::Object(v) = v else {
        unreachable!("a map")
    };
    Message::Tell {
        topic: topic.into(),
        v,
    }
}

#[tokio::test]
async fn another_computer_leads_this_one_and_lets_go_of_everything() {
    let (here, there) = (Dir::new("here"), Dir::new("there"));
    let rec = Arc::new(Mutex::new(RecordingInput::new()));
    let session = Session::start_with_backends(
        SessionConfig {
            dir: here.0.clone(),
            me: me("desk", DeviceKind::Linux),
            key: None,
            port: Some(0),
            ask: false,
            announce: false,
        },
        Some(Box::new(SharedInput(Arc::clone(&rec)))),
        None,
        Some(Vec::new()),
    )
    .await
    .expect("session");
    let (mac, mut events) = Hub::new(HubConfig {
        dir: there.0.clone(),
        me: me("mac", DeviceKind::Macos),
        key: None,
        port: Some(0),
        ask: false,
    })
    .await
    .expect("hub");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs();
    let id = session.hub().identity().me().clone();
    let offer = Offer::new(
        &id,
        session.hub().identity().public(),
        vec![IpAddr::V4(Ipv4Addr::LOCALHOST)],
        session.local_port(),
        now,
    );
    session.hub().set_offer(offer.clone());
    let desk = mac.pair_link(&offer.link()).await.expect("paired");

    // A computer is no phone, so nobody uses it as one.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let s = session.state();
    assert!(s.devices.iter().any(|d| d.id == "mac" && !d.active));

    // Nothing moves before the pointer has come over.
    mac.send(&desk, tell("edge.do", json!({ "k": 4, "d": true })));
    mac.send(&desk, tell("edge.ask", json!({})));
    mac.send(
        &desk,
        tell("edge.enter", json!({ "side": "left", "at": 0.5 })),
    );
    mac.send(&desk, tell("edge.do", json!({ "m": [50.0, 0.0] })));
    mac.send(&desk, tell("edge.do", json!({ "b": "left", "d": true })));
    mac.send(
        &desk,
        tell("edge.do", json!({ "k": 5, "d": true, "t": "b" })),
    );
    let mut can = false;
    let wait = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(e) = events.recv().await {
            if let HubEvent::Message(_, Message::Tell { topic, v }) = e {
                if topic == "edge.can" {
                    can = v.get("can") == Some(&json!(true));
                    return;
                }
            }
        }
    });
    wait.await.expect("an answer");
    assert!(can);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let got = rec.lock().expect("events").events.clone();
    assert!(!got.contains(&In::Key(4, true)), "{got:?}");
    assert!(got.contains(&In::Button(MouseButton::Left, true)));
    assert!(got.contains(&In::Key(5, true)));

    // It is pushed out at the left again.
    let pushed = tokio::time::timeout(Duration::from_secs(5), async {
        let mut next = tokio::time::interval(Duration::from_millis(15));
        loop {
            tokio::select! {
                _ = next.tick() => mac.send(&desk, tell("edge.do", json!({ "m": [-30.0, 0.0] }))),
                e = events.recv() => {
                    if let Some(HubEvent::Message(_, Message::Tell { topic, v })) = e {
                        if topic == "edge.out" {
                            return v;
                        }
                    }
                }
            }
        }
    })
    .await
    .expect("pushed out");
    assert_eq!(pushed.get("side"), Some(&json!("left")));

    // The link is cut with a key and a button held.
    drop(mac);
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let done = {
                let r = rec.lock().expect("events");
                r.held_keys.is_empty() && r.held_buttons.is_empty()
            };
            if done {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("nothing stays held");
}

#[cfg(target_os = "linux")]
#[test]
fn hotkeys_and_the_mouse_are_heard_on_a_real_x_server() {
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use yfph_engine::edge::{Got, Side};
    use yfph_engine::hotkeys::Want;

    let name = format!(":{}", 1000 + std::process::id() % 700);
    let Ok(mut child) = Command::new("Xvfb")
        .args([
            &name,
            "-screen",
            "0",
            "800x600x24",
            "-nolisten",
            "tcp",
            "-noreset",
        ])
        .stderr(Stdio::null())
        .spawn()
    else {
        eprintln!("no Xvfb here, nothing tested");
        return;
    };
    struct End<'a>(&'a mut std::process::Child);
    impl Drop for End<'_> {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let _end = End(&mut child);
    std::env::set_var("DISPLAY", &name);
    std::env::remove_var("WAYLAND_DISPLAY");
    let tool = |a: &[&str]| {
        Command::new("xdotool")
            .args(a)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let ready = (0..100).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        tool(&["getmouselocation"])
    });
    if ready {
        let soon = Duration::from_secs(3);
        let (tx, fired) = mpsc::channel();
        let tx = Mutex::new(tx);
        let mut keys = yfph_engine::hotkeys::system(
            Arc::new(move |id| {
                let _ = tx.lock().expect("sender").send(id.to_owned());
            }),
            None,
        );
        let want = |id: &str, k: &[u16]| Want {
            id: id.into(),
            text: id.into(),
            keys: k.to_vec(),
        };
        assert!(keys.set(&[want("mute", &[224, 226, 16])]).is_empty());
        assert!(tool(&["key", "ctrl+alt+m"]));
        assert_eq!(fired.recv_timeout(soon).as_deref(), Ok("mute"));
        // Somebody else wants the same keys.
        let mut other = yfph_engine::hotkeys::system(Arc::new(|_| {}), None);
        let why = other.set(&[want("x", &[224, 226, 16]), want("y", &[224, 226, 17])]);
        assert_eq!(why.keys().collect::<Vec<_>>(), ["x"]);
        // Taken away, they are free again.
        assert!(keys.set(&[]).is_empty());
        assert!(other.set(&[want("x", &[224, 226, 16])]).is_empty());
        drop((keys, other));

        let (tx, got) = mpsc::channel();
        let mut cap = yfph_engine::edge::system(tx).expect("capture");
        assert!(tool(&["mousemove", "798", "300"]));
        assert!(tool(&["mousemove_relative", "20", "0"]));
        assert!(tool(&["mousemove_relative", "20", "0"]));
        let out = std::iter::from_fn(|| got.recv_timeout(soon).ok()).find_map(|g| match g {
            Got::Move { out, .. } => out,
            _ => None,
        });
        let (side, at) = out.expect("pushed");
        assert_eq!(side, Side::Right);
        assert!((at - 0.5).abs() < 0.01);
        cap.grab(true);
        std::thread::sleep(Duration::from_millis(100));
        assert!(tool(&["key", "shift+a"]));
        assert!(tool(&["click", "4"]));
        let all: Vec<Got> =
            std::iter::from_fn(|| got.recv_timeout(Duration::from_millis(700)).ok()).collect();
        assert!(
            all.iter()
                .any(|g| matches!(g, Got::Key { code: 4, down: true, text: Some(t) } if t == "A")),
            "{all:?}"
        );
        assert!(all.contains(&Got::Wheel { dx: 0.0, dy: 15.0 }), "{all:?}");
        cap.grab(false);
    }
    assert!(ready || !tool(&["version"]), "Xvfb did not start");
}

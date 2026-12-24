use super::*;
use yfph_core::hub::{Hub, HubConfig};
use yfph_core::model::DeviceKind;

type Sent = Arc<Mutex<Vec<Vec<u8>>>>;
type Playing = Arc<Mutex<Option<Fill>>>;

struct FakePort(Sent);
impl Port for FakePort {
    fn send(&mut self, msg: &[u8]) {
        if msg != [0xf8] {
            self.0.lock().unwrap().push(msg.to_vec());
        }
    }
}

struct FakePorts(Sent);
impl Ports for FakePorts {
    fn own(&self) -> bool {
        true
    }
    fn names(&self) -> Vec<String> {
        vec!["Synth".to_owned()]
    }
    fn open(&self, name: Option<&str>) -> Result<Box<dyn Port>, String> {
        match name {
            Some("Gone") => Err("Gone is not there.".to_owned()),
            _ => Ok(Box::new(FakePort(Arc::clone(&self.0)))),
        }
    }
}

struct Rig {
    pads: Arc<Pads>,
    sent: Sent,
    playing: Playing,
    dir: PathBuf,
    events: tokio::sync::broadcast::Receiver<yfph_core::model::CoreEvent>,
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// What a feature needs to talk, with a folder of its own.
pub async fn talk(name: &str) -> (Talk, tokio::sync::broadcast::Receiver<CoreEvent>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("yfph_feature_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (hub, _) = Hub::new(HubConfig {
        dir: dir.clone(),
        me: yfph_core::model::Me {
            id: "pc".into(),
            name: "pc".into(),
            kind: DeviceKind::Linux,
            can: vec![],
        },
        key: None,
        port: Some(0),
        ask: false,
    })
    .await
    .unwrap();
    let (tx, events) = tokio::sync::broadcast::channel(256);
    (Talk::new(Arc::new(hub), tx, dir.clone()), events, dir)
}

async fn rig(name: &str) -> Rig {
    let (talk, events, dir) = talk(name).await;
    std::fs::create_dir_all(dir.join("music")).unwrap();
    let (sent, playing) = (Sent::default(), Playing::default());
    let p = Arc::clone(&playing);
    let pads = Pads::new(
        &talk,
        Box::new(FakePorts(Arc::clone(&sent))),
        Box::new(move |fill| {
            *p.lock().unwrap() = Some(fill);
            Ok(Box::new(()))
        }),
        Some(dir.join("music")),
    );
    Rig {
        pads,
        sent,
        playing,
        dir,
        events,
    }
}

impl Rig {
    fn tell(&self, topic: &str, v: Value) {
        self.tell_as("", topic, v);
    }

    fn tell_as(&self, who: &str, topic: &str, v: Value) {
        let v = v.as_object().unwrap().clone();
        PadsFeature(Arc::clone(&self.pads)).on_tell(&Who::from(who), topic, v);
    }

    async fn ask(&mut self, topic: &str, mut v: Value) -> JsonMap {
        v["q"] = json!(7);
        self.tell(topic, v);
        loop {
            let e = tokio::time::timeout(Duration::from_secs(20), self.events.recv());
            if let CoreEvent::Told { topic: t, v, .. } = e.await.unwrap().unwrap() {
                if t == topic && v.get("q") == Some(&json!(7)) {
                    return v;
                }
            }
        }
    }

    fn notes(&self) -> Vec<Vec<u8>> {
        let g = self.sent.lock().unwrap();
        g.iter().filter(|m| m[0] < 0xa0).cloned().collect()
    }

    /// How loud the next tenth of a second is.
    fn loudness(&self) -> f32 {
        let mut out = vec![0.0; 9_600];
        match self.playing.lock().unwrap().as_mut() {
            Some(f) => f(&mut out),
            None => return 0.0,
        }
        out.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    async fn until(&self, what: &str, ok: impl Fn(&Self) -> bool) {
        let from = Instant::now();
        while !ok(self) {
            assert!(
                from.elapsed() < Duration::from_secs(10),
                "waiting for {what}"
            );
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

use yfph_core::model::CoreEvent;

/// Every note that is on is let go once, and never twice.
fn in_pairs(notes: &[Vec<u8>]) {
    let mut on = std::collections::HashSet::new();
    for m in notes {
        let key = (m[0] & 0x0f, m[1]);
        if m[0] & 0xf0 == 0x90 {
            assert!(on.insert(key), "{key:?} is on twice");
        } else {
            assert!(on.remove(&key), "{key:?} was not on");
        }
    }
    assert!(on.is_empty(), "still on: {on:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn notes_come_in_pairs_also_when_the_phone_is_gone() {
    let r = rig("pairs").await;
    r.tell("pads", json!({"on": true}));
    r.until("the port", |r| r.pads.lock().port.is_some()).await;
    r.tell_as("a", "pads.hit", json!({"pad": 0, "v": 1.0}));
    r.tell_as("a", "pads.hit", json!({"key": 64, "v": 0.5}));
    // C minor has no E, so this is the same key once more.
    r.tell_as("b", "pads.hit", json!({"key": 63, "v": 0.5}));
    r.tell_as("a", "pads.hit", json!({"key": 64, "v": 0}));
    r.until("notes", |r| r.notes().len() == 4).await;
    assert_eq!(r.notes()[0], [0x99, 36, 127]);
    assert_eq!(r.notes()[1], [0x90, 63, 64]);
    assert!(r.loudness() > 0.2);
    PadsFeature(Arc::clone(&r.pads)).on_gone(&"a".into());
    PadsFeature(Arc::clone(&r.pads)).on_gone(&"b".into());
    r.until("silence", |r| r.pads.lock().on.is_empty()).await;
    in_pairs(&r.notes());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_beat_plays_and_a_take_opens_with_the_same_notes() {
    let mut r = rig("take").await;
    r.tell("pads", json!({"on": true}));
    r.tell(
        "pads.set",
        json!({"tempo": 240, "root": 0, "scale": "minor"}),
    );
    r.until("the port", |r| r.pads.lock().port.is_some()).await;
    r.ask("pads.rec", json!({"on": true})).await;
    r.tell("pads.hit", json!({"pad": 15, "v": 1.0}));
    r.tell("pads.hit", json!({"pad": 9, "v": 1.0}));
    // Three beats at 240.
    r.until("the beat", |r| r.notes().len() > 24).await;
    r.tell("pads.beat", json!({"on": false}));
    r.until("its end", |r| {
        !r.pads.lock().beat && r.pads.lock().on.len() == 1
    })
    .await;
    let got = r.ask("pads.rec", json!({"on": false})).await;
    assert!(got.contains_key("name"), "{got:?}");
    let name = got["name"].as_str().unwrap();
    let file = std::fs::read(r.dir.join("music/yfph").join(name)).unwrap();
    let (tempo, notes) = crate::music::take::tests::read(&file);
    assert!((tempo - 240.0).abs() < 0.1);
    let notes: Vec<Vec<u8>> = notes.iter().map(|n| n.1.to_vec()).collect();
    in_pairs(&notes);
    // The second bass pad is an E, which C minor makes an E flat.
    assert!(notes.contains(&vec![0x91, 39, 127]));
    let live = r.notes();
    assert_eq!(notes[..live.len()], live[..]);
    // Nothing played is no file.
    r.ask("pads.rec", json!({"on": true})).await;
    assert!(r.ask("pads.rec", json!({"on": false})).await["error"].is_object());
}

#[tokio::test(flavor = "multi_thread")]
async fn songs_are_found_loaded_and_heard_but_no_other_file() {
    let mut r = rig("songs").await;
    let song = crate::music::decks::tests::song(120.0, 0.0, 12.0);
    let mut wav =
        b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x80\xbb\0\0\0\xee\x02\0\x04\0\x10\0data"
            .to_vec();
    wav.extend((song.len() as u32 * 2).to_le_bytes());
    wav.extend(song.iter().flat_map(|s| s.to_le_bytes()));
    let at = r.dir.join("music/Party/Fast one.wav");
    let whole = wav.len() as u32 - 8;
    wav[4..8].copy_from_slice(&whole.to_le_bytes());
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(&at, &wav).unwrap();
    std::fs::write(r.dir.join("secret.wav"), &wav).unwrap();

    let got = r.ask("pads.songs", json!({"find": "party FAST"})).await;
    assert_eq!(got["songs"][0]["name"], "Fast one");
    assert_eq!(got["songs"][0]["folder"], "Party");
    let none = r.ask("pads.songs", json!({"find": "slow"})).await;
    assert_eq!(
        (none["songs"].as_array().unwrap().len(), &none["any"]),
        (0, &json!(true))
    );

    let secret = r.dir.join("secret.wav").to_string_lossy().into_owned();
    assert!(r.ask("pads.load", json!({"deck": 0, "id": secret})).await["error"].is_object());
    let id = got["songs"][0]["id"].clone();
    let got = r.ask("pads.load", json!({"deck": 0, "id": id})).await;
    assert!(got.get("error").is_none(), "{got:?}");
    let deck = || r.pads.show()["decks"][0].clone();
    assert_eq!(
        (&deck()["title"], &deck()["bpm"]),
        (&json!("Fast one"), &json!(120.0))
    );
    r.tell("pads.deck", json!({"deck": 0, "do": "play"}));
    r.until("music", |r| r.loudness() > 0.2).await;
    // All the way to the other deck, this one is silent.
    r.tell("pads.set", json!({"cross": 1.0, "reverb": 0.0}));
    r.until("silence", |r| r.loudness() < 0.01).await;
    r.tell("pads.deck", json!({"deck": 0, "do": "eject"}));
    r.until("an empty deck", |r| {
        r.pads.show()["decks"][0]["title"].is_null()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_port_that_is_gone_is_told_and_settings_stay() {
    let r = rig("port").await;
    r.tell("pads", json!({"on": true}));
    r.tell(
        "pads.set",
        json!({"port": "Gone", "snap": false, "root": 9}),
    );
    r.until("why", |r| {
        r.pads.show()["midi_error"] == "Gone is not there."
    })
    .await;
    r.tell("pads.set", json!({"port": "Synth"}));
    r.until("the port", |r| r.pads.show()["midi"] == true).await;
    assert!(r.pads.show()["midi_error"].is_null());
    let saved = std::fs::read_to_string(r.dir.join(FILE)).unwrap();
    let k: Knobs = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        (k.port.as_deref(), k.snap, k.root),
        (Some("Synth"), false, 9)
    );
    // Without the snap an E stays an E.
    r.tell("pads.hit", json!({"key": 64, "v": 1.0}));
    r.until("a note", |r| r.notes().contains(&vec![0x90, 64, 127]))
        .await;
}

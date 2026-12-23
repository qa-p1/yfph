use super::*;
use crate::features::pads::tests::talk;
use crate::input::{RecordedInputEvent, RecordingInput, SharedInput};
use crate::speech::ear::Words;
use crate::speech::listen::tests::voice;

#[derive(Default)]
struct Shared {
    who: Mutex<Option<(DeviceId, JsonMap)>>,
    look: Mutex<Option<Look>>,
    say: Mutex<String>,
    pictures: Mutex<Option<watch::Receiver<Option<Shot>>>>,
}

struct Fake(Arc<Shared>);
struct Says(Arc<Shared>);

impl Ear for Says {
    fn hear(&mut self, _: &[f32], _: Option<&str>, _: bool) -> Result<Words, AppFailure> {
        Ok(Words {
            text: grab(&self.0.say).clone(),
            lang: "en".into(),
        })
    }
}

impl Desk for Fake {
    fn who(&self) -> Option<(DeviceId, JsonMap)> {
        grab(&self.0.who).clone()
    }
    fn picture(&self, _: &DeviceId) -> Option<watch::Receiver<Option<Shot>>> {
        grab(&self.0.pictures).clone()
    }
    fn eyes(&self) -> Result<Seen, AppFailure> {
        let s = Arc::clone(&self.0);
        Ok(Box::new(move |_| *grab(&s.look)))
    }
    fn ear(&self, _: PathBuf) -> Result<Box<dyn Ear>, AppFailure> {
        Ok(Box::new(Says(Arc::clone(&self.0))))
    }
    fn press(&self, name: &str) -> Option<Hit> {
        (name == "send").then(|| Hit::Pressed("Send".into()))
    }
    fn open(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn quiet(&self, _: &DeviceId) {
        *grab(&self.0.who) = None;
    }
}

fn until(what: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

struct Test {
    a: Arc<Access>,
    s: Arc<Shared>,
    got: Arc<Mutex<RecordingInput>>,
}

async fn start(name: &str, settings: Value) -> Test {
    let (t, _, _) = talk(name).await;
    let s = Arc::new(Shared::default());
    let map = settings.as_object().cloned().unwrap_or_default();
    *grab(&s.who) = Some(("pixel".into(), map));
    let got = Arc::new(Mutex::new(RecordingInput::new()));
    let input: Input = Arc::new(Mutex::new(Box::new(SharedInput(Arc::clone(&got)))));
    let a = Access::new(
        &t,
        Box::new(Fake(Arc::clone(&s))),
        input,
        Arc::new(|_| {}),
        Arc::new(|_, _| {}),
    );
    Test { a, s, got }
}

impl Test {
    fn events(&self) -> Vec<RecordedInputEvent> {
        grab(&self.got).events.clone()
    }
}

#[test]
fn every_move_of_the_face_that_is_used_has_a_name() {
    for m in BROWS.iter().chain(&DOWN).chain(&UP) {
        assert!(MOVES.contains(m), "{m}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_face_moves_the_mouse_and_clicks() {
    let t = start("access_head", json!({ "head": true, "speed": 0.5 })).await;
    let (tx, rx) = watch::channel(None);
    *grab(&t.s.pictures) = Some(rx);
    *grab(&t.s.look) = Some(Look::default());
    let s = Arc::clone(&t.s);
    let film = std::thread::spawn(move || {
        let frame = Arc::new(Frame::new_blank(64, 64, 0));
        while grab(&s.who).is_some() {
            let shot = Shot {
                frame: Arc::clone(&frame),
                rotation: 90,
                at: Instant::now(),
            };
            let _ = tx.send(Some(shot));
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    until("ready", || grab(&t.a.inner).ready);
    assert!(
        t.events().is_empty(),
        "looking straight ahead moves nothing"
    );
    *grab(&t.s.look) = Some(Look {
        yaw: 15.0,
        ..Look::default()
    });
    until("moves", || {
        let e = t.events();
        let right = e
            .iter()
            .filter(|e| matches!(e, RecordedInputEvent::Move(dx, _) if *dx > 0));
        right.count() > 10
    });
    *grab(&t.s.look) = Some(Look::default());
    std::thread::sleep(Duration::from_millis(400));
    *grab(&t.s.look) = Some(Look {
        brow: 0.7,
        ..Look::default()
    });
    let clicks = || {
        let e = t.events();
        let down = e
            .iter()
            .filter(|e| matches!(e, RecordedInputEvent::Button(_, true)));
        down.count()
    };
    until("a click", || clicks() == 1);
    *grab(&t.s.look) = None;
    until("no face", || !grab(&t.a.inner).face);
    assert_eq!(clicks(), 1);
    *grab(&t.s.who) = None;
    until("off", || !grab(&t.a.inner).ready);
    let _ = film.join();
}

#[tokio::test(flavor = "multi_thread")]
async fn spoken_orders_are_done() {
    let t = start("access_voice", json!({ "voice": true })).await;
    let say = |s: &str| {
        s.clone_into(&mut grab(&t.s.say));
        for mut pcm in [voice(1.2, 0.2), vec![0.0; 24_000]] {
            pcm = pcm.iter().flat_map(|x| [*x; 3]).collect();
            for b in pcm.chunks(4_800) {
                let _ = grab(&t.a.sound).send(("pixel".into(), b.to_vec()));
            }
        }
    };
    until("needs a model", || grab(&t.a.inner).no_voice.is_some());
    // Models are found by their size.
    let at = t.a.models.path("speech-quick.bin");
    std::fs::create_dir_all(at.parent().expect("a folder")).expect("a folder");
    let f = std::fs::File::create(&at).expect("a file");
    f.set_len(t.a.models.size("quick").all).expect("a size");
    until("hears", || grab(&t.a.inner).hearing);
    say("Click Send.");
    until("sent", || grab(&t.a.inner).did == "Clicked Send");
    say("Click Cancel.");
    until("missing", || {
        grab(&t.a.inner).did == "Nothing here is called Cancel"
    });
    say("Scroll down.");
    until("scrolled", || grab(&t.a.inner).did == "Down");
    let down: f32 = t
        .events()
        .iter()
        .filter_map(|e| match e {
            RecordedInputEvent::Scroll(_, dy) => Some(*dy),
            _ => None,
        })
        .sum();
    assert!((down + SCROLL).abs() < 1.0, "{down}");
    say("What a lovely day.");
    until("talk", || grab(&t.a.inner).said == "What a lovely day.");
    assert_eq!(grab(&t.a.inner).did, "");
    say("Stop listening.");
    until("off", || !grab(&t.a.inner).hearing);
}

use super::*;
use crate::features::pads::tests::talk;
use crate::speech::ear::Words;
use crate::speech::listen::tests::voice;

/// A computer with a text field.
#[derive(Default)]
struct Shared {
    who: Mutex<Option<(DeviceId, JsonMap)>>,
    field: Mutex<String>,
    takes: Mutex<Option<bool>>,
    front: Mutex<String>,
    did: Mutex<Vec<String>>,
    /// What the ear says, one after the other.
    script: Mutex<VecDeque<Words>>,
    captions: Mutex<Vec<(String, String)>>,
}

struct Fake(Arc<Shared>);
struct Script(Arc<Shared>);

impl Ear for Script {
    fn hear(&mut self, _: &[f32], _: Option<&str>, english: bool) -> Result<Words, AppFailure> {
        if english {
            return Ok(Words {
                text: "In English.".into(),
                lang: "en".into(),
            });
        }
        Ok(grab(&self.0.script).front().cloned().unwrap_or_default())
    }
}

struct Tone;
impl Loopback for Tone {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        std::thread::sleep(Duration::from_millis(20));
        for (i, f) in out.chunks_mut(2).enumerate() {
            f.fill((i as f32 * 0.03).sin() * 0.3);
        }
        out.len()
    }
}

impl Desk for Fake {
    fn who(&self) -> Option<(DeviceId, JsonMap)> {
        grab(&self.0.who).clone()
    }
    fn write(&self, s: &str, back: u32) {
        let mut g = grab(&self.0.field);
        for _ in 0..back {
            g.pop();
        }
        g.push_str(s);
    }
    fn line(&self) {
        grab(&self.0.field).push('\n');
    }
    fn open(&self, app: &str) -> Result<(), String> {
        grab(&self.0.did).push(format!("open {app}"));
        Ok(())
    }
    fn knows(&self, app: &str) -> bool {
        app == "chrome"
    }
    fn mute(&self) -> bool {
        grab(&self.0.did).push("mute".into());
        true
    }
    fn stop(&self, _: &DeviceId) {
        grab(&self.0.did).push("stop".into());
        *grab(&self.0.who) = None;
    }
    fn front(&self) -> (Option<String>, Option<bool>) {
        (Some(grab(&self.0.front).clone()), *grab(&self.0.takes))
    }
    fn tv(&self, s: &str) {
        grab(&self.0.did).push(format!("tv {s}"));
    }
    fn sound(&self) -> Result<Box<dyn Loopback>, AppFailure> {
        Ok(Box::new(Tone))
    }
    fn level(&self, _: &DeviceId, _: f32) {}
    fn captions(&self, old: &str, now: &str) -> Result<(), AppFailure> {
        grab(&self.0.captions).push((old.into(), now.into()));
        Ok(())
    }
    fn ear(&self, _: PathBuf) -> Result<Box<dyn Ear>, AppFailure> {
        Ok(Box::new(Script(Arc::clone(&self.0))))
    }
}

struct Rig {
    d: Arc<Dictate>,
    s: Arc<Shared>,
    dir: PathBuf,
}

async fn rig(name: &str, model: bool) -> Rig {
    let (talk, _, dir) = talk(name).await;
    std::fs::create_dir_all(dir.join("speech")).unwrap();
    if model {
        // As long as the real one, but empty.
        let f = std::fs::File::create(dir.join("speech/speech-quick.bin")).unwrap();
        f.set_len(59_707_625).unwrap();
    }
    let s = Arc::new(Shared::default());
    *grab(&s.front) = "Mail".into();
    Rig {
        d: Dictate::new(&talk, Box::new(Fake(Arc::clone(&s)))),
        s,
        dir,
    }
}

impl Rig {
    fn set(&self, v: Value) {
        let phone = DeviceId::from("phone");
        *grab(&self.s.who) = Some((phone, v.as_object().unwrap().clone()));
        std::thread::sleep(Duration::from_millis(400));
    }

    /// Somebody says something, and pauses.
    fn say(&self, words: &str, lang: &str) {
        grab(&self.s.script).push_back(Words {
            text: words.into(),
            lang: lang.into(),
        });
        let mut pcm = voice(0.5, 0.0);
        pcm.extend(voice(0.7, 0.25));
        pcm.extend(voice(1.2, 0.0));
        let pcm: Vec<f32> = pcm.iter().flat_map(|s| [*s; 3]).collect();
        let phone = DeviceId::from("phone");
        for c in pcm.chunks(4_800) {
            let _ = grab(&self.d.sound).send(Sound::Phone(phone.clone(), c.to_vec()));
        }
        // The thread is done with it when it has rested.
        std::thread::sleep(Duration::from_millis(700));
        grab(&self.s.script).pop_front();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn words_are_typed_and_commands_are_done() {
    let r = rig("dictate_type", true).await;
    r.set(json!({ "mode": "type" }));
    assert_eq!(r.d.show()["on"], true);
    r.say("Hey team, the new build is ready.", "en");
    r.say("New line. Please test the camera first.", "en");
    let field = || grab(&r.s.field).clone();
    let both = "Hey team, the new build is ready.\nPlease test the camera first.";
    assert_eq!(field(), both);
    r.say("Delete that.", "en");
    assert_eq!(field(), "Hey team, the new build is ready.\n");
    let v = r.d.show();
    assert_eq!(
        (v["did"].as_str(), v["lines"].as_array().map(Vec::len)),
        (Some("Deleted"), Some(1))
    );
    // In another program nothing is taken away.
    *grab(&r.s.front) = "Chat".into();
    r.say("Delete that.", "en");
    assert_eq!(field(), "Hey team, the new build is ready.\n");
    assert_eq!(r.d.show()["did"], "Nothing to delete");
    r.say("Open Chrome. Mute me.", "en");
    assert_eq!(*grab(&r.s.did), ["open chrome", "mute"]);
    // Where no text goes, nothing is typed: letters would be shortcuts there.
    *grab(&r.s.takes) = Some(false);
    r.say("Kill it.", "en");
    assert_eq!(field(), "Hey team, the new build is ready.\n");
    assert!(r.d.show()["why"].as_str().unwrap().contains("Click into"));
    r.say("Stop listening.", "en");
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(r.d.show()["on"], false);
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn captions_come_from_the_sound_of_the_computer() {
    let r = rig("dictate_captions", true).await;
    grab(&r.s.script).push_back(Words {
        text: "Good evening.".into(),
        lang: "en".into(),
    });
    r.set(json!({ "mode": "captions", "sound": "pc" }));
    let shows = |r: &Rig, what: &(String, String)| {
        // A busy machine can take a while.
        for _ in 0..200 {
            if grab(&r.s.captions).contains(what) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    };
    let words = (String::new(), "Good evening.".to_owned());
    assert!(shows(&r, &words), "{:?}", grab(&r.s.captions));
    assert_eq!(r.d.show()["now"], "Good evening.");
    *grab(&r.s.who) = None;
    for _ in 0..100 {
        if grab(&r.s.captions).last().is_some_and(|c| c.1.is_empty()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // The last words count, and then nothing is left over the screen.
    assert_eq!(r.d.show()["lines"][0]["text"], "Good evening.");
    assert_eq!(
        grab(&r.s.captions).last().unwrap(),
        &(String::new(), String::new())
    );
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_translation_says_what_it_needs() {
    let r = rig("dictate_translate", true).await;
    r.set(json!({ "mode": "translate", "to": "fr", "over": false }));
    r.say("Der Hund ist im Garten.", "de");
    let v = r.d.show();
    assert_eq!(v["missing"], json!(["de-en", "en-fr"]));
    assert_eq!(v["pairs"][0]["id"], "de-en");
    assert_eq!(v["lines"][0]["also"], Value::Null);
    // Any language into English: the ear does it alone.
    r.set(json!({ "mode": "translate", "to": "en", "over": false }));
    r.say("Pies jest w ogrodzie.", "pl");
    assert_eq!(r.d.show()["lines"][1]["also"], "In English.");
    r.set(json!({ "mode": "tv" }));
    r.say("Cat films.", "en");
    assert_eq!(*grab(&r.s.did), ["tv Cat films"]);
    assert!(grab(&r.s.captions).is_empty());
    let _ = std::fs::remove_dir_all(&r.dir);
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_model_it_says_so() {
    let r = rig("dictate_none", false).await;
    r.set(json!({ "mode": "type" }));
    let v = r.d.show();
    assert!(v["why"].as_str().unwrap().contains("speech model"), "{v}");
    assert_eq!(
        (v["models"][0]["have"].clone(), v["models"][0]["mb"].clone()),
        (json!(false), json!(60.0))
    );
    let _ = std::fs::remove_dir_all(&r.dir);
}

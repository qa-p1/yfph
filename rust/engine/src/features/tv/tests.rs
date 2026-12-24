use super::*;
use crate::features::pads::tests::talk;
use crate::tv::Volume;
use yfph_core::model::CoreEvent;

type Log = Arc<Mutex<Vec<String>>>;

/// A TV at home that asks for a code the first time.
struct Fake {
    log: Log,
    on: Arc<Mutex<bool>>,
}

struct FakeRemote(Log, bool);
impl Remote for FakeRemote {
    fn key(&mut self, k: Key) -> Did {
        if !self.1 {
            return Err(Trouble::Code);
        }
        grab(&self.0).push(format!("key {k:?}"));
        Ok(())
    }
    fn text(&mut self, s: &str) -> Did {
        grab(&self.0).push(format!("text {s}"));
        Ok(())
    }
    fn apps(&mut self) -> Vec<App> {
        vec![App {
            id: "n".into(),
            name: "Films".into(),
        }]
    }
    fn launch(&mut self, id: &str) -> Did {
        grab(&self.0).push(format!("launch {id}"));
        Ok(())
    }
    fn volume(&mut self) -> Option<Volume> {
        Some(Volume {
            level: 0.28,
            muted: false,
        })
    }
    fn code(&mut self, c: &str) -> Did {
        self.1 = c == "1234";
        if self.1 {
            Ok(())
        } else {
            Err(Trouble::no("That is not the code on the TV."))
        }
    }
    fn tick(&mut self) -> Did {
        if self.1 {
            Ok(())
        } else {
            Err(Trouble::Code)
        }
    }
    fn secret(&self) -> Option<String> {
        Some("key".into())
    }
}

struct FakePlayer(Log);
impl Player for FakePlayer {
    fn show(&mut self, m: &Media) -> Did {
        grab(&self.0).push(format!("show {} {} {}", m.mime, m.title, m.url));
        Ok(())
    }
    fn play(&mut self, on: bool) -> Did {
        grab(&self.0).push(format!("play {on}"));
        Ok(())
    }
    fn stop(&mut self) -> Did {
        grab(&self.0).push("stop".into());
        Ok(())
    }
    fn jump(&mut self, _: f64) -> Did {
        Ok(())
    }
    fn volume(&mut self) -> Option<Volume> {
        None
    }
    fn set_volume(&mut self, v: f32) -> Did {
        grab(&self.0).push(format!("volume {v}"));
        Ok(())
    }
}

fn info() -> TvInfo {
    TvInfo {
        id: "tv1".into(),
        name: "Living room".into(),
        ip: IpAddr::from([127, 0, 0, 1]),
        remote: Some(RemoteKind::Android),
        player: Some(PlayerKind::Cast { port: 8009 }),
    }
}

impl World for Fake {
    fn look(&self, _: Duration) -> Vec<TvInfo> {
        vec![info()]
    }
    fn at(&self, ip: IpAddr) -> Option<TvInfo> {
        (ip == IpAddr::from([127, 0, 0, 1])).then(info)
    }
    fn open(&self, _: &TvInfo, secret: Option<String>) -> Did<Parts> {
        if !*grab(&self.on) {
            return Err(Trouble::Off);
        }
        let known = secret.is_some();
        Ok((
            Some(Box::new(FakeRemote(Arc::clone(&self.log), known))),
            Some(Box::new(FakePlayer(Arc::clone(&self.log)))),
        ))
    }
    fn mac(&self, _: IpAddr) -> Option<String> {
        Some("aa:bb:cc:dd:ee:ff".into())
    }
    fn wake(&self, mac: &str) {
        grab(&self.log).push(format!("wake {mac}"));
        *grab(&self.on) = true;
    }
}

struct Rig {
    f: TvFeature,
    log: Log,
    on: Arc<Mutex<bool>>,
    events: tokio::sync::broadcast::Receiver<CoreEvent>,
    dir: PathBuf,
}

async fn rig(name: &str) -> Rig {
    let (talk, events, dir) = talk(name).await;
    let (log, on) = (Log::default(), Arc::new(Mutex::new(true)));
    let world = Fake {
        log: Arc::clone(&log),
        on: Arc::clone(&on),
    };
    Rig {
        f: TvFeature(Tvs::new(&talk, Box::new(world), Weak::new())),
        log,
        on,
        events,
        dir,
    }
}

impl Rig {
    async fn ask(&mut self, topic: &str, mut v: Value) -> Result<JsonMap, String> {
        v["q"] = json!(1);
        self.f
            .on_tell(&Who::default(), topic, v.as_object().unwrap().clone());
        loop {
            let e = tokio::time::timeout(Duration::from_secs(10), self.events.recv());
            if let CoreEvent::Told { topic: t, v, .. } = e.await.unwrap().unwrap() {
                if t == topic && v.contains_key("q") {
                    return match v.get("error") {
                        Some(e) => Err(e["message"].as_str().unwrap().to_owned()),
                        None => Ok(v),
                    };
                }
            }
        }
    }

    async fn until(&self, what: &str, ok: impl Fn(&Value) -> bool) -> Value {
        let from = Instant::now();
        loop {
            let v = self.f.0.show();
            if ok(&v) {
                return v;
            }
            assert!(from.elapsed() < Duration::from_secs(10), "{what}: {v}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    fn has(&self, s: &str) -> bool {
        grab(&self.log).iter().any(|l| l.starts_with(s))
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tv_is_found_paired_used_and_woken() {
    let mut r = rig("tv_use").await;
    let on = json!({ "on": true });
    r.f.on_tell(&Who::default(), "tv", on.as_object().unwrap().clone());
    let v = r.until("found", |v| v["tvs"][0]["id"] == "tv1").await;
    assert_eq!(
        (&v["state"], &v["tvs"][0]["known"]),
        (&json!("none"), &json!(false))
    );
    r.ask("tv.use", json!({ "id": "tv1" })).await.unwrap();
    r.until("the code", |v| v["state"] == "code").await;
    let e = r.ask("tv.key", json!({ "k": "ok" })).await.unwrap_err();
    assert!(e.contains("code"));
    let e = r.ask("tv.code", json!({ "code": "9" })).await.unwrap_err();
    assert!(e.contains("not the code"));
    r.ask("tv.code", json!({ "code": "1234" })).await.unwrap();
    let v = r
        .until("on", |v| v["state"] == "on" && v["volume"].is_number())
        .await;
    assert_eq!(
        (&v["apps"][0]["name"], &v["exact"]),
        (&json!("Films"), &json!(true))
    );
    r.ask("tv.key", json!({ "k": "volume_up" })).await.unwrap();
    r.ask("tv.text", json!({ "s": "cats" })).await.unwrap();
    r.ask("tv.launch", json!({ "id": "n" })).await.unwrap();
    r.ask("tv.volume", json!({ "v": 0.5 })).await.unwrap();
    for want in ["key VolumeUp", "text cats", "launch n", "volume 0.5"] {
        assert!(r.has(want), "{want}: {:?}", grab(&r.log));
    }
    // It was kept, so the next start needs no code. Off, the power button wakes it.
    let kept = std::fs::read_to_string(r.dir.join(FILE)).unwrap();
    assert!(kept.contains("\"key\"") && kept.contains("aa:bb:cc:dd:ee:ff"));
    *grab(&r.on) = false;
    r.ask("tv.use", json!({ "id": "tv1" })).await.unwrap();
    r.until("off", |v| v["state"] == "off").await;
    let e = r.ask("tv.key", json!({ "k": "up" })).await.unwrap_err();
    assert!(e.contains("does not answer"));
    r.ask("tv.key", json!({ "k": "power" })).await.unwrap();
    assert!(r.has("wake aa:bb"));
    r.until("on again", |v| v["state"] == "on").await;
    r.ask("tv.forget", json!({ "id": "tv1" })).await.unwrap();
    assert_eq!(r.f.0.show()["state"], "none");
    assert!(r.ask("tv.add", json!({ "ip": "tv" })).await.is_err());
    assert!(r.ask("tv.add", json!({ "ip": "10.0.0.1" })).await.is_err());
    r.ask("tv.add", json!({ "ip": " 127.0.0.1 " }))
        .await
        .unwrap();
    assert_eq!(r.f.0.show()["at"], "tv1");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_photo_is_turned_and_shown() {
    let mut r = rig("tv_show").await;
    r.ask("tv.look", json!({})).await.unwrap();
    r.until("found", |v| v["tvs"][0]["id"] == "tv1").await;
    r.ask("tv.use", json!({ "id": "tv1" })).await.unwrap();
    std::fs::create_dir_all(r.dir.join("incoming")).unwrap();
    let mut png = Vec::new();
    image::RgbImage::new(40, 30)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let put = |id: &str| std::fs::write(r.dir.join("incoming").join(id), &png).unwrap();
    put("a");
    let v = json!({ "upload": "a", "name": "Beach.png" });
    r.ask("tv.show", v).await.unwrap();
    let show = grab(&r.log).last().unwrap().clone();
    assert!(
        show.starts_with("show image/jpeg Beach http://127.0.0.1:"),
        "{show}"
    );
    let url = show.rsplit(' ').next().unwrap().to_owned();
    let got = tokio::task::spawn_blocking(move || {
        let mut b = Vec::new();
        use std::io::Read;
        let mut a = ureq::get(&url).call().unwrap();
        a.body_mut().as_reader().read_to_end(&mut b).unwrap();
        b
    });
    let photo = image::load_from_memory(&got.await.unwrap()).unwrap();
    assert_eq!((photo.width(), photo.height()), (40, 30));
    assert_eq!(r.f.0.show()["showing"]["what"], "photo");
    r.ask("tv.play", json!({ "on": false })).await.unwrap();
    assert_eq!(r.f.0.show()["showing"]["plays"], false);
    r.ask("tv.stop", json!({})).await.unwrap();
    assert!(r.f.0.show()["showing"].is_null() && r.has("stop"));
    let v = json!({ "upload": "b", "name": "notes.txt" });
    assert!(r.ask("tv.show", v).await.unwrap_err().contains("JPG"));
    let _ = std::fs::remove_dir_all(&r.dir);
}

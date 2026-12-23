//! The whole way: phone core, encrypted link, WebRTC, media host, virtual devices.

mod support;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::json;
use support::{here, FakePhone};
use tokio::sync::watch;
use yfph_core::message::Command;
use yfph_core::model::{DeviceKind, FailureCode, LinkStatus, Me, RoleId, RoleRun};
use yfph_engine::gamepad::{buttons, Pad, PadState};
use yfph_engine::input::{RecordedInputEvent, RecordingInput, SharedInput};
use yfph_engine::media::host::Parts;
use yfph_engine::media::loopback::Loopback;
use yfph_engine::media::rtc::I420View;
use yfph_engine::media::screen::extra::Extra;
use yfph_engine::media::screen::{Bgra, Grab, Place, ScreenError, ScreenSource};
use yfph_engine::session::{Session, SessionConfig};
use yfph_engine::vcam::{VCam, VCamError};
use yfph_engine::vmic::{VMic, VMicError};

#[derive(Default)]
struct Got {
    cam_open: bool,
    cam_ready: bool,
    pictures: Vec<((u32, u32), u8)>,
    mic_open: bool,
    sound: Vec<f32>,
    pads: Vec<PadState>,
    loop_open: Option<bool>,
    /// Screens that are being taken now.
    screens: Vec<ScreenSource>,
    screen_gone: bool,
    extras: usize,
    extras_made: usize,
}

type Shared = Arc<Mutex<Got>>;

struct Cam(Shared, (u32, u32));
impl VCam for Cam {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError> {
        assert_eq!(
            (p.width, p.height),
            self.1,
            "apps must never see another size"
        );
        let mid = p.y[p.y_stride * (p.height as usize / 2 - 2) + p.width as usize / 2];
        self.0.lock().unwrap().pictures.push((self.1, mid));
        Ok(())
    }
    fn used_by(&self) -> Option<String> {
        Some("Zoom".to_owned())
    }
    fn size(&self) -> (u32, u32) {
        self.1
    }
}
impl Drop for Cam {
    fn drop(&mut self) {
        self.0.lock().unwrap().cam_open = false;
    }
}

struct Mic(Shared);
impl VMic for Mic {
    fn push(&mut self, s: &[f32]) -> Result<(), VMicError> {
        self.0.lock().unwrap().sound.extend_from_slice(s);
        Ok(())
    }
}
impl Drop for Mic {
    fn drop(&mut self) {
        self.0.lock().unwrap().mic_open = false;
    }
}

struct Tone(Shared, u64, Instant);
impl Loopback for Tone {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        // As fast as a sound card would.
        let due = Duration::from_micros(self.1 * 1_000_000 / 48_000);
        if let Some(wait) = due.checked_sub(self.2.elapsed()) {
            std::thread::sleep(wait);
        }
        for s in out.chunks_mut(2) {
            // Up and down, so that no moment sounds like another one.
            let t = self.1 as f32 / 48_000.0;
            let sway = 60.0 * (t * 4.1).sin() + 25.0 * (t * 11.3).sin();
            s.fill((t * 440.0 * std::f32::consts::TAU + sway).sin() * 0.5);
            self.1 += 1;
        }
        out.len()
    }
}
impl Drop for Tone {
    fn drop(&mut self) {
        self.0.lock().unwrap().loop_open = None;
    }
}

/// Left half dark, right half (and the middle) bright. An extra screen is bright all over.
struct FakeScreen(Shared, ScreenSource, u64);
impl Grab for FakeScreen {
    fn next(&mut self, _: Duration, take: &mut dyn FnMut(Bgra<'_>)) -> Result<bool, ScreenError> {
        if self.0.lock().unwrap().screen_gone {
            return Err(ScreenError::Gone);
        }
        let extra = self.1 == ScreenSource::Display("extra".into());
        let (w, h) = (640usize, 360usize);
        let data: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let v = if extra || i % w >= w / 2 - 20 {
                    230
                } else {
                    20
                };
                [v, v, v, 0]
            })
            .collect();
        self.2 += 1;
        take(Bgra {
            width: w,
            height: h,
            stride: w * 4,
            data: &data,
        });
        std::thread::sleep(Duration::from_millis(15));
        Ok(true)
    }
}
impl Drop for FakeScreen {
    fn drop(&mut self) {
        self.0.lock().unwrap().screens.retain(|s| *s != self.1);
    }
}

struct OneExtra(Shared);
impl Drop for OneExtra {
    fn drop(&mut self) {
        self.0.lock().unwrap().extras -= 1;
    }
}

struct Controller(Shared, watch::Receiver<(u8, u8)>);
impl Pad for Controller {
    fn set(&mut self, s: &PadState) {
        self.0.lock().unwrap().pads.push(*s);
    }
    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        self.1.clone()
    }
}

fn parts(got: &Shared) -> Parts {
    let (e, f) = (Arc::clone(got), Arc::clone(got));
    let (a, b, c, d) = (
        Arc::clone(got),
        Arc::clone(got),
        Arc::clone(got),
        Arc::clone(got),
    );
    Parts {
        cam: Arc::new(move |size, _| {
            let mut g = a.lock().unwrap();
            if !g.cam_ready {
                return Err(VCamError::NeedsSetup("Set up the camera once.".to_owned()));
            }
            g.cam_open = true;
            drop(g);
            Ok(Box::new(Cam(Arc::clone(&a), size)) as Box<dyn VCam>)
        }),
        mic: Arc::new(move || {
            b.lock().unwrap().mic_open = true;
            Ok(Box::new(Mic(Arc::clone(&b))) as Box<dyn VMic>)
        }),
        loopback: Arc::new(move |quiet| {
            c.lock().unwrap().loop_open = Some(quiet);
            Ok(Box::new(Tone(Arc::clone(&c), 0, Instant::now())) as Box<dyn Loopback>)
        }),
        pad: Arc::new(move || {
            Ok(Box::new(Controller(Arc::clone(&d), watch::channel((0, 0)).1)) as Box<dyn Pad>)
        }),
        screen: Arc::new(move |s| {
            let mut g = e.lock().unwrap();
            if g.screen_gone {
                return Err(ScreenError::Gone);
            }
            g.screens.push(s.clone());
            drop(g);
            Ok(Box::new(FakeScreen(Arc::clone(&e), s.clone(), 0)) as Box<dyn Grab>)
        }),
        extra: Arc::new(move |_, _| {
            let mut g = f.lock().unwrap();
            g.extras += 1;
            g.extras_made += 1;
            drop(g);
            Ok(Extra {
                source: ScreenSource::Display("extra".into()),
                others: Vec::new(),
                size: (1_000, 600),
                put: Arc::new(|_, _| {}),
                keep: Box::new(OneExtra(Arc::clone(&f))),
            })
        }),
        // The second half of the desktop.
        place: Arc::new(|_| {
            Some(Place {
                x: 0.5,
                y: 0.0,
                w: 0.5,
                h: 1.0,
            })
        }),
        mic_used_by: Arc::new(|| Some("Teams".to_owned())),
        models: PathBuf::from("../../assets/models"),
        backgrounds: vec![PathBuf::from("../../assets/backgrounds")],
        sounds: PathBuf::from("../../assets/sounds"),
        peer: here(),
    }
}

struct Desk {
    session: Arc<Session>,
    got: Shared,
    dir: PathBuf,
    input: SharedInput<RecordingInput>,
}

async fn desk(name: &str) -> Desk {
    let dir = std::env::temp_dir().join(format!("yfph_media_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let got = Shared::default();
    got.lock().unwrap().cam_ready = true;
    let input = SharedInput(Arc::new(Mutex::new(RecordingInput::new())));
    let session = Session::start_with_parts(
        SessionConfig {
            dir: dir.join("pc"),
            me: Me {
                id: "pc".into(),
                name: "Desk".into(),
                kind: DeviceKind::Linux,
                can: vec![],
            },
            key: None,
            port: Some(0),
            ask: false,
            announce: false,
        },
        Some(Box::new(SharedInput(Arc::clone(&input.0)))),
        None,
        Some(Vec::new()),
        Some(parts(&got)),
    )
    .await
    .expect("session");
    Desk {
        session,
        got,
        dir,
        input,
    }
}

impl Desk {
    async fn phone(&self, name: &str) -> FakePhone {
        let p = FakePhone::start(&self.dir.join(name), name);
        self.session
            .run_command(Command::ShowPairing)
            .await
            .unwrap();
        let link = self.session.state().offer.unwrap().link;
        p.run(json!({"t": "pair.link", "link": link}))
            .await
            .unwrap();
        until("connected", || {
            let s = self.session.state();
            s.devices.iter().any(|x| x.link == LinkStatus::Connected)
        })
        .await;
        p
    }

    /// What the computer's mouse, keyboard and pen were told.
    fn events(&self) -> Vec<RecordedInputEvent> {
        self.input.0.lock().unwrap().events.clone()
    }

    fn run(&self, phone: &str, role: RoleId) -> RoleRun {
        self.session
            .state()
            .roles
            .get(phone)
            .and_then(|r| r.get(&role))
            .map_or(RoleRun::Off, |s| s.run)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(12);
    while !ok() {
        assert!(Instant::now() < end, "still waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phones_camera_becomes_the_computers_camera() {
    let d = desk("cam").await;
    let p = d.phone("pixel").await;
    p.role("role.start", "camera", json!({"res": 720, "fps": 30}))
        .await;
    until("pictures", || d.got.lock().unwrap().pictures.len() > 20).await;
    assert_eq!(d.got.lock().unwrap().pictures[0].0, (1280, 720));
    assert_eq!(d.run("pixel", RoleId::Camera), RoleRun::On);
    until("who uses it", || {
        p.role_state("camera")["used_by"] == "Zoom"
    })
    .await;
    assert_eq!(p.role_state("camera")["run"], "on");

    // Other sharpness: other apps get the new size at once, the phone hears of the change.
    p.role("role.change", "camera", json!({"res": 1080})).await;
    until("1080p", || {
        d.got
            .lock()
            .unwrap()
            .pictures
            .last()
            .is_some_and(|p| p.0 == (1920, 1080))
    })
    .await;
    assert!(p.local().contains(&"change camera".to_owned()));

    p.role("role.stop", "camera", json!({})).await;
    until("camera closed", || !d.got.lock().unwrap().cam_open).await;
    until("off", || d.run("pixel", RoleId::Camera) == RoleRun::Off).await;
    assert!(p.local().ends_with(&["stop camera".to_owned()]));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_computer_can_start_and_stop_the_camera_too() {
    let d = desk("remote").await;
    let p = d.phone("pixel").await;
    let start = |on: bool| {
        let (phone_id, role) = ("pixel".to_owned(), RoleId::Camera);
        if on {
            Command::StartRole {
                phone_id,
                role,
                settings: Default::default(),
            }
        } else {
            Command::StopRole { phone_id, role }
        }
    };
    d.session.run_command(start(true)).await.unwrap();
    until("pictures", || d.got.lock().unwrap().pictures.len() > 5).await;
    until("on here", || d.run("pixel", RoleId::Camera) == RoleRun::On).await;
    d.session.run_command(start(false)).await.unwrap();
    until("closed", || !d.got.lock().unwrap().cam_open).await;
    until("phone stopped", || {
        p.local().contains(&"stop camera".to_owned())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_setup_is_told_and_heals_by_itself() {
    let d = desk("setup").await;
    d.got.lock().unwrap().cam_ready = false;
    let p = d.phone("pixel").await;
    p.role("role.start", "camera", json!({})).await;
    until("the reason", || {
        p.role_state("camera")["problem"]["code"] == "needs_setup"
    })
    .await;
    let here = d.session.state().roles["pixel"][&RoleId::Camera].clone();
    assert_eq!(here.problem.unwrap().code, FailureCode::NeedsSetup);
    until("the phone's camera stays on", || {
        p.role_state("camera")["run"] == "on"
            && p.role_state("camera")["problem"]["code"] == "needs_setup"
    })
    .await;
    d.got.lock().unwrap().cam_ready = true;
    until("healed", || {
        p.role_state("camera")["problem"].is_null() && !d.got.lock().unwrap().pictures.is_empty()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_link_shows_a_still_and_comes_back() {
    let d = desk("lost").await;
    let p = d.phone("pixel").await;
    p.role("role.start", "camera", json!({"res": 720})).await;
    until("pictures", || d.got.lock().unwrap().pictures.len() > 10).await;
    d.session.hub().cut(&"pixel".into());
    until("phone stops", || {
        p.local().contains(&"stop camera".to_owned())
    })
    .await;
    assert!(d.got.lock().unwrap().cam_open, "the call keeps its camera");
    until("on again", || {
        p.local().iter().filter(|l| *l == "start camera").count() == 2
            && d.run("pixel", RoleId::Camera) == RoleRun::On
    })
    .await;
    let n = d.got.lock().unwrap().pictures.len();
    until("new pictures", || {
        d.got.lock().unwrap().pictures.len() > n + 15
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phones_microphone_becomes_the_computers_microphone() {
    let d = desk("mic").await;
    let p = d.phone("pixel").await;
    let plain = json!({"denoise": false, "steady": false});
    p.role("role.start", "mic", plain).await;
    until("sound", || d.got.lock().unwrap().sound.len() > 48_000).await;
    let loud = |s: &[f32]| s.iter().fold(0f32, |m, v| m.max(v.abs()));
    {
        let g = d.got.lock().unwrap();
        assert!(loud(&g.sound[g.sound.len() - 9_600..]) > 0.05);
    }
    until("levels", || p.seen.lock().unwrap().levels > 5).await;
    until("who listens", || p.role_state("mic")["used_by"] == "Teams").await;

    p.role("role.change", "mic", json!({"muted": true})).await;
    until("silence", || {
        let g = d.got.lock().unwrap();
        loud(&g.sound[g.sound.len() - 4_800..]) < 1e-3
    })
    .await;
    // Silence keeps flowing, so that no app hangs.
    let n = d.got.lock().unwrap().sound.len();
    until("silence flows", || {
        d.got.lock().unwrap().sound.len() > n + 4_800
    })
    .await;

    p.role("role.stop", "mic", json!({})).await;
    until("closed", || !d.got.lock().unwrap().mic_open).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_voice_for_dictation_arrives_and_is_not_the_microphone() {
    let d = desk("dictate").await;
    let p = d.phone("pixel").await;
    let heard: Arc<Mutex<Vec<f32>>> = Arc::default();
    let to = Arc::clone(&heard);
    let media = Arc::clone(d.session.media().unwrap());
    media.on_dictate_sound(Arc::new(move |id, pcm| {
        assert_eq!(id.as_str(), "pixel");
        to.lock().unwrap().extend(pcm);
    }));
    p.role("role.start", "dictate", json!({"mode": "type"}))
        .await;
    until("a voice", || heard.lock().unwrap().len() > 48_000).await;
    let loud = heard
        .lock()
        .unwrap()
        .iter()
        .fold(0f32, |m, v| m.max(v.abs()));
    assert!(loud > 0.1, "{loud}");
    let on = media.wanted(RoleId::Dictate);
    assert_eq!(on[0].1.settings["mode"], "type");
    assert!(!d.got.lock().unwrap().mic_open);
    p.role("role.stop", "dictate", json!({})).await;
    until("stopped", || media.wanted(RoleId::Dictate).is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_face_for_easy_control_is_not_a_webcam() {
    let d = desk("head").await;
    let p = d.phone("pixel").await;
    let media = Arc::clone(d.session.media().unwrap());
    p.role("role.start", "access", json!({"head": true})).await;
    until("a face", || {
        let v = media.head(&"pixel".into());
        v.is_some_and(|r| r.borrow().as_ref().is_some_and(|s| s.frame.width > 100))
    })
    .await;
    assert!(!d.got.lock().unwrap().cam_open);
    p.role("role.stop", "access", json!({})).await;
    until("stopped", || media.head(&"pixel".into()).is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_becomes_a_fox_for_the_webcam_and_for_vtuber_apps() {
    let d = desk("avatar").await;
    let p = d.phone("pixel").await;
    // Even sides, as a camera has them.
    let at = std::path::Path::new("tests/pictures/portrait.jpg");
    let photo = yfph_engine::media::fx::blend::load_background_i420(at, 480, 640).unwrap();
    *p.photo.lock().unwrap() = Some(photo);
    let ear = std::net::UdpSocket::bind(("127.0.0.1", 39_539)).unwrap();
    ear.set_nonblocking(true).unwrap();
    p.role("role.start", "avatar", json!({"model": "fox"}))
        .await;
    // The nose of the fox is in the middle of the picture for everybody.
    until("a fox in the call", || {
        let g = d.got.lock().unwrap();
        g.cam_open && g.pictures.last().is_some_and(|(s, _)| *s == (1_920, 1_080))
    })
    .await;
    until("a fox on the phone", || {
        p.sees("mask").is_some_and(|f| {
            let (w, h) = (f.width as usize, f.height as usize);
            // Blue at the side, orange between the ears.
            let at =
                |x: usize, y: usize| (f.u[y / 2 * (w / 2) + x / 2], f.v[y / 2 * (w / 2) + x / 2]);
            let (side, fur) = (at(w / 20, h / 2), at(w / 2, h / 3));
            side.0 > 180 && fur.0 < 90 && fur.1 > 150
        })
    })
    .await;
    let mut all = Vec::new();
    until("a smile for other apps", || {
        let mut b = [0u8; 4_096];
        while let Ok(n) = ear.recv(&mut b) {
            all.extend_from_slice(&b[..n]);
        }
        let name = b"MouthSmileLeft\0\0";
        let at = all.windows(name.len()).rposition(|w| w == name);
        at.and_then(|i| all.get(i + 16..i + 20))
            .is_some_and(|v| f32::from_be_bytes(v.try_into().unwrap()) > 0.4)
    })
    .await;
    // Only data: other apps lose the webcam, and the phone still sees the fox.
    p.role("role.change", "avatar", json!({"send_as": "vtuber"}))
        .await;
    until("no webcam", || !d.got.lock().unwrap().cam_open).await;
    let media = Arc::clone(d.session.media().unwrap());
    assert!(media.behind(&"pixel".into()).is_some());
    p.role("role.stop", "avatar", json!({})).await;
    until("stopped", || media.behind(&"pixel".into()).is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_computers_sound_plays_on_the_phone() {
    let d = desk("sound").await;
    let p = d.phone("pixel").await;
    p.role("role.start", "pc_sound", json!({"mute_pc": true}))
        .await;
    until("sound on the phone", || {
        p.seen.lock().unwrap().heard > 48_000
    })
    .await;
    assert!(p.seen.lock().unwrap().loudest > 0.4);
    assert_eq!(d.got.lock().unwrap().loop_open, Some(true));
    p.role("role.change", "pc_sound", json!({"mute_pc": false}))
        .await;
    until("speakers on", || {
        d.got.lock().unwrap().loop_open == Some(false)
    })
    .await;
    let n = p.seen.lock().unwrap().heard;
    until("still sounding", || {
        p.seen.lock().unwrap().heard > n + 24_000
    })
    .await;
    p.role("role.stop", "pc_sound", json!({})).await;
    until("closed", || d.got.lock().unwrap().loop_open.is_none()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_phones_play_at_the_same_moment() {
    let d = desk("speakers").await;
    let (a, b) = (d.phone("pixel").await, d.phone("iphone").await);
    let on = json!({"together": true});
    a.core.speaker().turn(true);
    a.role("role.start", "pc_sound", on.clone()).await;
    tokio::time::sleep(Duration::from_millis(900)).await;
    // The second one comes later.
    b.core.speaker().turn(true);
    b.role("role.start", "pc_sound", on).await;
    tokio::time::sleep(Duration::from_millis(1_800)).await;
    let (pa, pb) = (a.core.speaker(), b.core.speaker());
    let heard = tokio::task::spawn_blocking(move || {
        // One phone is asked 5 ms before a sound is heard, the other 40 ms.
        let now = yfph_core::clock::now_ms;
        let begun = now() + 60.0;
        let mut both = [Vec::<f32>::new(), Vec::new()];
        while both[1].len() < 48_000 * 3 {
            for (p, out, early) in [(&pa, 0, 5.0), (&pb, 1, 40.0)] {
                let next = begun + both[out].len() as f64 / 48.0;
                if now() + early >= next {
                    let mut buf = [0f32; 960];
                    p.fill(&mut buf, next, 48_000.0);
                    both[out].extend(buf.iter().step_by(2));
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        both
    })
    .await
    .unwrap();
    let [x, y] = heard;
    let loud = |v: &[f32]| v.iter().fold(0f32, |m, s| m.max(s.abs()));
    assert!(loud(&x) > 0.3 && loud(&y) > 0.3);
    // How far one is behind the other in the last second: the shift where both are most alike.
    let from = 48_000 * 3 / 2;
    let alike = |shift: i32| -> f32 {
        (0..24_000)
            .map(|i| x[from + i] * y[(from as i32 + i as i32 + shift) as usize])
            .sum()
    };
    let best = (-1_440..1_440).max_by(|p, q| alike(*p).total_cmp(&alike(*q)));
    let ms = f64::from(best.unwrap()) / 48.0;
    println!("apart {ms} ms");
    assert!(ms.abs() < 1.0, "{ms} ms apart");
    // One phone alone hears it as before, over a call.
    a.role("role.change", "pc_sound", json!({"together": false}))
        .await;
    until("a call", || a.sees_stream("pcsound")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_is_a_game_controller() {
    let d = desk("pad").await;
    let p = d.phone("pixel").await;
    p.role("role.start", "gamepad", json!({})).await;
    let mut seq = 0;
    until("buttons", || {
        seq += 1;
        p.press(
            seq,
            PadState {
                buttons: buttons::A,
                lx: 30_000,
                ..PadState::neutral()
            },
        );
        d.got
            .lock()
            .unwrap()
            .pads
            .iter()
            .any(|s| s.buttons == buttons::A && s.lx > 28_000)
    })
    .await;
    // The phone goes quiet: nothing stays pressed.
    until("released", || {
        d.got.lock().unwrap().pads.last() == Some(&PadState::neutral())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn two_phones_are_two_cameras_with_one_on_air() {
    let d = desk("two").await;
    let a = d.phone("a").await;
    let b = d.phone("b").await;
    a.role("role.start", "camera", json!({"res": 720})).await;
    b.role(
        "role.start",
        "camera",
        json!({"res": 720, "active": "b", "fade": false}),
    )
    .await;
    until("both", || {
        d.run("a", RoleId::Camera) == RoleRun::On && d.run("b", RoleId::Camera) == RoleRun::On
    })
    .await;
    let mut previews = d.session.subscribe_preview();
    d.session
        .media()
        .unwrap()
        .watch_previews("", ["a".to_owned(), "b".to_owned()].into());
    let mut seen = std::collections::HashSet::new();
    let end = Instant::now() + Duration::from_secs(8);
    while seen.len() < 2 && Instant::now() < end {
        if let Ok(Ok(f)) = tokio::time::timeout(Duration::from_secs(1), previews.recv()).await {
            seen.insert(f.device_id);
        }
    }
    assert_eq!(seen.len(), 2, "a preview for each phone");
    assert_eq!(
        d.session.media().unwrap().camera().plan().active.as_deref(),
        Some("b")
    );
    b.role("role.stop", "camera", json!({})).await;
    let n = d.got.lock().unwrap().pictures.len();
    until("the other camera takes over", || {
        d.got.lock().unwrap().pictures.len() > n + 10
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_sees_the_screen_and_touches_it() {
    let d = desk("remote_screen").await;
    let p = d.phone("pixel").await;
    p.role("role.start", "remote", json!({"fps": 30})).await;
    until("the screen on the phone", || {
        p.sees("remote")
            .is_some_and(|f| (f.width, f.height) == (640, 360))
    })
    .await;
    let f = p.sees("remote").unwrap();
    let row = &f.y[180 * 640..][..640];
    assert!(row[100] < 60 && row[540] > 180, "{} {}", row[100], row[540]);

    // Half as wide, then only the bright half of it.
    p.role("role.change", "remote", json!({"max_side": 320}))
        .await;
    until("smaller", || {
        p.sees("remote").is_some_and(|f| f.width == 320)
    })
    .await;
    p.role(
        "role.change",
        "remote",
        json!({"part": {"x": 0.5, "y": 0.0, "w": 0.5, "h": 1.0}}),
    )
    .await;
    until("one part", || {
        p.sees("remote")
            .is_some_and(|f| f.y[10] > 180 && (f.width, f.height) == (284, 320))
    })
    .await;

    // The middle of that screen is three quarters across the whole desktop.
    p.run(json!({"input": {"t": "in.point", "x": 0.5, "y": 0.25, "on": "remote"}}))
        .await
        .unwrap();
    p.run(json!({"input": {"t": "in.pen", "x": 1.0, "y": 1.0, "p": 0.5, "d": true, "n": true, "on": "remote"}}))
        .await
        .unwrap();
    until("touched", || d.events().len() >= 2).await;
    let got = d.events();
    assert_eq!(got[0], RecordedInputEvent::MoveTo(0.75, 0.25));
    assert!(matches!(got[1], RecordedInputEvent::Pen(p) if p.x == 1.0 && p.down));

    // Another window, on the same stream.
    p.role(
        "role.change",
        "remote",
        json!({"source": {"kind": "window", "id": "7"}}),
    )
    .await;
    until("the window", || {
        d.got.lock().unwrap().screens == [ScreenSource::Window("7".into())]
    })
    .await;
    d.got.lock().unwrap().screen_gone = true;
    until("the reason", || {
        p.role_state("remote")["problem"]["code"] == "not_found"
    })
    .await;
    d.got.lock().unwrap().screen_gone = false;

    p.role("role.stop", "remote", json!({})).await;
    until("closed", || d.got.lock().unwrap().screens.is_empty()).await;
    until(
        "the pen is lifted",
        || matches!(d.events().last(), Some(RecordedInputEvent::Pen(p)) if !p.near && !p.down),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_an_extra_screen_while_it_is_there() {
    let d = desk("extra").await;
    let p = d.phone("pixel").await;
    let extend = json!({"mode": "extend", "w": 2400, "h": 1080});
    p.role("role.start", "screen", extend).await;
    until("the extra screen", || {
        p.sees("screen").is_some_and(|f| f.y[10] > 180)
    })
    .await;
    assert_eq!(d.got.lock().unwrap().extras, 1);
    p.role("role.change", "screen", json!({"mode": "mirror"}))
        .await;
    until("mirrors", || p.sees("screen").is_some_and(|f| f.y[10] < 60)).await;
    until("the extra one is gone", || {
        d.got.lock().unwrap().extras == 0
    })
    .await;
    p.role("role.change", "screen", json!({"mode": "extend"}))
        .await;
    until("back", || d.got.lock().unwrap().extras == 1).await;
    d.session.hub().cut(&"pixel".into());
    // It comes back at once, with a new screen, and the old one does not stay behind.
    until("a new screen after the link was lost", || {
        let g = d.got.lock().unwrap();
        (g.extras_made, g.extras) == (3, 1)
    })
    .await;
    p.role("role.stop", "screen", json!({})).await;
    until("gone", || d.got.lock().unwrap().extras == 0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_screen_can_be_a_camera() {
    let d = desk("screen_cam").await;
    let p = d.phone("pixel").await;
    p.role("role.start", "camera", json!({"res": 720})).await;
    until("pictures", || d.got.lock().unwrap().pictures.len() > 5).await;
    let on = json!({"t": "tell", "topic": "director", "v": {"with_screen": true, "active": "screen", "fade": false}});
    d.session
        .run_command(serde_json::from_value(on).unwrap())
        .await
        .unwrap();
    // The middle of the test screen is bright, that of the test camera is not.
    until("the screen in the call", || {
        let g = d.got.lock().unwrap();
        g.pictures.last().is_some_and(|p| p.1 > 200)
    })
    .await;
    p.role("role.stop", "camera", json!({})).await;
    until("closed", || d.got.lock().unwrap().screens.is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_screen_of_a_phone_is_shown_kept_and_filmed() {
    use std::collections::HashSet;
    let d = desk("phoneview").await;
    let p = d.phone("pixel").await;
    *p.size.lock().unwrap() = (360, 780);
    p.role("role.start", "phone_screen", json!({})).await;
    let media = d.session.media().expect("media");
    until("pictures", || {
        media
            .phone_screen(&"pixel".into())
            .is_some_and(|v| v.borrow().is_some())
    })
    .await;

    // The window that shows it gets the whole picture, not a small one.
    let mut seen = d.session.subscribe_preview();
    media.watch_previews("", HashSet::from(["phone:pixel".to_owned()]));
    let shown = tokio::time::timeout(Duration::from_secs(5), seen.recv());
    let shown = shown.await.expect("in time").expect("a picture");
    assert_eq!(shown.device_id, "phone:pixel");
    assert_eq!((shown.width, shown.height), (360, 780));

    let ask = |topic: &'static str, v: serde_json::Value| {
        let session = Arc::clone(&d.session);
        async move {
            let mut told = session.subscribe_events();
            let mut v = v.as_object().cloned().unwrap();
            v.insert("q".into(), json!(topic));
            session
                .run_command(Command::Tell {
                    to: String::new(),
                    topic: topic.into(),
                    v,
                })
                .await
                .unwrap();
            loop {
                if let yfph_core::model::CoreEvent::Told { v, .. } = told.recv().await.unwrap() {
                    if v.get("q") == Some(&json!(topic)) {
                        return v;
                    }
                }
            }
        }
    };
    let shot = ask("phone.shot", json!({"phone": "pixel"})).await;
    let path = shot["path"].as_str().expect("path");
    let png = image::open(path).expect("a picture");
    assert_eq!((png.width(), png.height()), (360, 780));

    ask("phone.record", json!({"phone": "pixel", "on": true})).await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    let film = ask("phone.record", json!({"phone": "pixel", "on": false})).await;
    let file = std::fs::File::open(film["path"].as_str().expect("path")).expect("film");
    let size = file.metadata().unwrap().len();
    let r = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).expect("mp4");
    assert!(r.duration() > Duration::from_millis(800));
    for f in [&shot, &film] {
        std::fs::remove_file(f["path"].as_str().unwrap()).expect("clean up");
    }

    p.role("role.stop", "phone_screen", json!({})).await;
    until("gone", || media.phone_screen(&"pixel".into()).is_none()).await;
    let none = ask("phone.shot", json!({"phone": "pixel"})).await;
    assert!(none["error"]["message"]
        .as_str()
        .unwrap()
        .contains("Show the screen"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_desk_is_a_camera_of_its_own_and_takes_over() {
    let d = desk("deskcam").await;
    let p = d.phone("pixel").await;
    p.role("role.start", "camera", json!({"res": 720})).await;
    until("camera", || {
        d.run("pixel", RoleId::Camera) == RoleRun::On && !d.got.lock().unwrap().pictures.is_empty()
    })
    .await;
    p.role("role.stop", "camera", json!({})).await;
    p.role(
        "role.start",
        "scan",
        json!({"res": 720, "desk": [0.2, 0.2, 0.8, 0.2, 0.9, 0.9, 0.1, 0.9]}),
    )
    .await;
    until("desk", || d.run("pixel", RoleId::Scan) == RoleRun::On).await;
    let plan = d.session.media().unwrap().camera().plan();
    assert!(plan.on["pixel"].desk.is_some());
    let n = d.got.lock().unwrap().pictures.len();
    until("its pictures", || {
        d.got.lock().unwrap().pictures.len() > n + 10
    })
    .await;
    p.role("role.stop", "scan", json!({})).await;
    until("closed", || {
        d.session.media().unwrap().camera().plan().on.is_empty()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_watches_and_the_other_one_hears_of_it() {
    let d = desk("watching").await;
    let room = d.phone("nursery").await;
    let mine = d.phone("mine").await;
    room.role("role.start", "watch", json!({"mode": "baby"}))
        .await;
    until("watching", || {
        d.run("nursery", RoleId::Watch) == RoleRun::On
    })
    .await;
    // The picture has something that always moves.
    let told = |p: &FakePhone, topic: &str| -> Vec<serde_json::Value> {
        let g = p.seen.lock().unwrap();
        g.events
            .iter()
            .filter(|e| e["topic"] == topic)
            .map(|e| e["v"].clone())
            .collect()
    };
    until("an alert", || !told(&mine, "watch.alert").is_empty()).await;
    let a = &told(&mine, "watch.alert")[0];
    assert_eq!(
        (&a["phone"], &a["kind"]),
        (&json!("nursery"), &json!("movement"))
    );
    assert!(
        told(&room, "watch.alert").is_empty(),
        "not where it happened"
    );

    // The other phone sees and hears the room.
    let say = |topic: &'static str, v: serde_json::Value| {
        mine.run(json!({"t": "tell", "to": "pc", "topic": topic, "v": v}))
    };
    say("look", json!({"on": true, "ids": ["watch:nursery"]}))
        .await
        .unwrap();
    until("its picture", || {
        told(&mine, "look")
            .iter()
            .any(|v| v["id"] == "watch:nursery")
    })
    .await;
    mine.role("role.start", "pc_sound", json!({"source": "nursery"}))
        .await;
    until("its sound", || {
        let g = mine.seen.lock().unwrap();
        g.heard > 48_000 && g.loudest > 0.05
    })
    .await;

    // It can switch the light on there, but nothing else that is not its business.
    say("watch", json!({"on": true})).await.unwrap();
    say(
        "watch.set",
        json!({"phone": "nursery", "patch": {"light": true, "lens": "front"}}),
    )
    .await
    .unwrap();
    until("the light", || {
        told(&mine, "watch").last().is_some_and(|v| {
            let s = &v["cams"][0]["set"];
            s["light"] == true && s["lens"].is_null()
        })
    })
    .await;

    // Stopped by a person: the film is kept, and nobody is alarmed.
    room.role("role.stop", "watch", json!({})).await;
    until("a film", || {
        told(&mine, "watch")
            .last()
            .is_some_and(|v| !v["clips"].as_array().unwrap().is_empty())
    })
    .await;
    let last = told(&mine, "watch").pop().unwrap();
    assert_eq!(last["clips"][0]["what"], "Moved around");
    assert!(last["cams"].as_array().unwrap().is_empty());
    say("watch.remove", json!({"id": last["clips"][0]["id"]}))
        .await
        .unwrap();
    until("removed", || {
        told(&mine, "watch")
            .last()
            .is_some_and(|v| v["clips"].as_array().unwrap().is_empty())
    })
    .await;
    assert!(told(&mine, "watch.alert")
        .iter()
        .all(|a| a["kind"] != "lost"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tag_starts_what_its_rule_says_but_no_script() {
    let d = desk("rules").await;
    let p = d.phone("pixel").await;
    let tell = |topic: &str, v: serde_json::Value| json!({"t": "tell", "topic": topic, "v": v});
    let rule = |scripts: bool, path: &str| {
        json!({"rule": {
        "id": "r1", "name": "When I tap the desk tag", "when": {"kind": "tag", "id": "desk"},
        "scripts": scripts, "then": [
            {"kind": "script", "args": {"path": path}},
            {"kind": "yfph", "args": {"do": "start", "id": "camera"}},
            {"kind": "keys", "args": {"codes": [224, 6]}},
        ]}})
    };
    let told = |topic: &'static str| {
        let g = p.seen.lock().unwrap();
        g.events
            .iter()
            .rev()
            .find(|e| e["topic"] == topic)
            .map(|e| e["v"].clone())
    };
    p.run(tell("auto.put", rule(true, "/yfph/not/there")))
        .await
        .unwrap();
    p.run(tell("auto", json!({"on": true}))).await.unwrap();
    until("the rule", || {
        told("auto").is_some_and(|v| v["rules"][0]["id"] == "r1")
    })
    .await;
    assert_eq!(told("auto").unwrap()["rules"][0]["scripts"], false);
    p.run(tell("auto.tag", json!({"id": "desk"})))
        .await
        .unwrap();
    until("the camera", || {
        d.run("pixel", RoleId::Camera) == RoleRun::On
    })
    .await;
    // The step that could not run is told, and the others ran.
    until("the log", || {
        told("auto").is_some_and(|v| {
            v["log"][0]["ok"] == false
                && v["log"][0]["why"].as_str().unwrap_or("").contains("script")
        })
    })
    .await;
    assert!(d.events().iter().any(|e| format!("{e:?}").contains("224")));

    // The computer allows it. A phone can change the rest, but another script asks again.
    let here = |v: serde_json::Value| {
        let cmd = serde_json::from_value(json!({"t": "tell", "topic": "auto.put", "v": v}));
        d.session.run_command(cmd.unwrap())
    };
    let allowed = || told("auto").map(|v| v["rules"][0]["scripts"].clone());
    here(rule(true, "/yfph/not/there")).await.unwrap();
    until("allowed", || allowed() == Some(json!(true))).await;
    p.run(tell("auto.put", rule(false, "/yfph/not/there")))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(allowed(), Some(json!(true)));
    p.run(tell("auto.put", rule(true, "/yfph/another")))
        .await
        .unwrap();
    until("asked again", || allowed() == Some(json!(false))).await;
    p.run(tell("plugins.get", json!({"id": "space-voices"})))
        .await
        .unwrap();
    until("voices", || {
        told("plugins").is_some_and(|v| v["voices"].as_array().is_some_and(|a| a.len() == 6))
    })
    .await;
}

//! A computer with stand-ins for its camera, microphone, sound, screen and controller.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{here, FakePhone};
use serde_json::json;
use tokio::sync::watch;
use yfph_core::message::Command;
use yfph_core::model::{DeviceKind, LinkStatus, Me, RoleId, RoleRun};
use yfph_engine::gamepad::{Pad, PadState};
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
pub struct Got {
    pub cam_open: bool,
    pub cam_ready: bool,
    pub pictures: Vec<((u32, u32), u8)>,
    pub mic_open: bool,
    pub sound: Vec<f32>,
    pub pads: Vec<PadState>,
    pub loop_open: Option<bool>,
    /// Screens that are being taken now.
    pub screens: Vec<ScreenSource>,
    pub screen_gone: bool,
    pub extras: usize,
    pub extras_made: usize,
}

pub type Shared = Arc<Mutex<Got>>;

pub struct Cam(Shared, (u32, u32));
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

pub struct Mic(Shared);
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

pub struct Tone(Shared, u64, Instant);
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
pub struct FakeScreen(Shared, ScreenSource, u64);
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

pub struct OneExtra(Shared);
impl Drop for OneExtra {
    fn drop(&mut self) {
        self.0.lock().unwrap().extras -= 1;
    }
}

pub struct Controller(Shared, watch::Receiver<(u8, u8)>);
impl Pad for Controller {
    fn set(&mut self, s: &PadState) {
        self.0.lock().unwrap().pads.push(*s);
    }
    fn rumble(&self) -> watch::Receiver<(u8, u8)> {
        self.1.clone()
    }
}

pub fn parts(got: &Shared) -> Parts {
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

pub struct Desk {
    pub session: Arc<Session>,
    pub got: Shared,
    pub dir: PathBuf,
    pub input: SharedInput<RecordingInput>,
}

pub async fn desk(name: &str) -> Desk {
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
    pub async fn phone(&self, name: &str) -> FakePhone {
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
    pub fn events(&self) -> Vec<RecordedInputEvent> {
        self.input.0.lock().unwrap().events.clone()
    }

    pub fn run(&self, phone: &str, role: RoleId) -> RoleRun {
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

pub async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    // Long, for a slow computer that runs all tests at once.
    let end = Instant::now() + Duration::from_secs(45);
    while !ok() {
        assert!(Instant::now() < end, "still waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

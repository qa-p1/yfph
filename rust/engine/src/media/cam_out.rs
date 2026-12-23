//! From the phones' pictures to the camera other apps see.
//!
//! One thread takes the newest picture of every phone, makes it upright, applies the look, lets the
//! [`Director`] choose and mix when there is more than one, and hands it to the virtual camera.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::{watch, Notify};
use yfph_core::model::DeviceId;

use crate::media::director::{Director, Pip};
use crate::media::framing::{fit_i420, reconnecting_still, Size};
use crate::media::fx::{CameraLook, Fx};
use crate::media::preview::i420_to_preview_rgba;
use crate::media::rtc::{Frame, Shot};
use crate::session::PreviewFrame;
use crate::vcam::{VCam, VCamError};

/// Opens the virtual camera at a size and speed.
pub type OpenCam = Arc<dyn Fn((u32, u32), u32) -> Result<Box<dyn VCam>, VCamError> + Send + Sync>;

/// What one camera should look like.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CamWish {
    pub look: CameraLook,
    pub mirror: bool,
    /// Extra zoom on the computer, 1 to 5.
    pub zoom: f32,
}

/// Everything the person chose, in one piece.
#[derive(Debug, Clone, PartialEq)]
pub struct CamPlan {
    /// Every camera that is on or coming back, in the order they joined.
    pub on: BTreeMap<DeviceId, CamWish>,
    pub size: (u32, u32),
    pub fps: u32,
    pub active: Option<DeviceId>,
    pub pip: Option<Pip>,
    pub fade: bool,
    pub auto_cut: bool,
}

impl Default for CamPlan {
    fn default() -> Self {
        Self {
            on: BTreeMap::new(),
            size: (1920, 1080),
            fps: 30,
            active: None,
            pip: None,
            fade: true,
            auto_cut: false,
        }
    }
}

/// What the camera thread reports back.
pub trait CamReport: Send + Sync {
    fn preview(&self, f: PreviewFrame);
    /// Who uses the camera, or why other apps cannot see it.
    fn camera_state(&self, used_by: Option<String>, problem: Option<VCamError>);
    /// The automatic cut chose another camera.
    fn cut_to(&self, id: &str);
    fn notice(&self, text: String);
}

struct Shared {
    plan: Mutex<CamPlan>,
    sources: Mutex<HashMap<DeviceId, watch::Receiver<Option<Shot>>>>,
    levels: Mutex<HashMap<DeviceId, f32>>,
    watched: Mutex<HashMap<String, HashSet<DeviceId>>>,
    wake: Notify,
    stop: AtomicBool,
}

pub struct CamOut {
    shared: Arc<Shared>,
    picture: watch::Receiver<Option<Arc<Frame>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Without a new picture for this long, apps see "yfph is reconnecting".
const STALE: Duration = Duration::from_secs(2);
const STILL_EVERY: Duration = Duration::from_millis(200);
const PREVIEW_EVERY: Duration = Duration::from_millis(66);

impl CamOut {
    pub fn start(
        open: OpenCam,
        models: PathBuf,
        backgrounds: Vec<PathBuf>,
        report: Arc<dyn CamReport>,
    ) -> Self {
        let shared = Arc::new(Shared {
            plan: Mutex::new(CamPlan::default()),
            sources: Mutex::new(HashMap::new()),
            levels: Mutex::new(HashMap::new()),
            watched: Mutex::new(HashMap::new()),
            wake: Notify::new(),
            stop: AtomicBool::new(false),
        });
        let (tx, picture) = watch::channel(None);
        let s = Arc::clone(&shared);
        let handle = tokio::runtime::Handle::current();
        let spawned = std::thread::Builder::new()
            .name("camera".to_owned())
            .spawn(move || {
                Run {
                    shared: s,
                    open,
                    report,
                    out: tx,
                    handle,
                    cam: None,
                    retry: None,
                    asked_use: None,
                    use_told: None,
                    director: None,
                    looks: HashMap::new(),
                    models,
                    backgrounds,
                    previews: HashMap::new(),
                }
                .run();
            });
        if let Err(e) = spawned {
            log::warn!("no thread for the camera: {e}");
        }
        Self { shared, picture }
    }

    pub fn set_plan(&self, plan: CamPlan) {
        *lock(&self.shared.plan) = plan;
        self.shared.wake.notify_one();
    }

    pub fn plan(&self) -> CamPlan {
        lock(&self.shared.plan).clone()
    }

    /// Pictures of `id` come from here from now on.
    pub fn add_source(&self, id: DeviceId, mut video: watch::Receiver<Option<Shot>>) {
        lock(&self.shared.sources).insert(id, video.clone());
        let shared = Arc::downgrade(&self.shared);
        tokio::spawn(async move {
            while video.changed().await.is_ok() {
                let Some(s) = shared.upgrade() else { return };
                s.wake.notify_one();
            }
        });
    }

    pub fn remove_source(&self, id: &DeviceId) {
        lock(&self.shared.sources).remove(id);
        self.shared.wake.notify_one();
    }

    pub fn level(&self, id: &DeviceId, rms: f32) {
        lock(&self.shared.levels).insert(id.clone(), rms);
    }

    /// Who shows which previews right now. Every window and page has its own list.
    pub fn watch(&self, who: &str, ids: HashSet<DeviceId>) {
        let mut g = lock(&self.shared.watched);
        if ids.is_empty() {
            g.remove(who);
        } else {
            g.insert(who.to_owned(), ids);
        }
    }

    pub fn is_watched(&self, id: &DeviceId) -> bool {
        lock(&self.shared.watched).values().any(|w| w.contains(id))
    }

    /// The finished picture, for recording and streaming.
    pub fn picture(&self) -> watch::Receiver<Option<Arc<Frame>>> {
        self.picture.clone()
    }
}

impl Drop for CamOut {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.wake.notify_one();
    }
}

type Kept = Option<(Box<dyn VCam>, (u32, u32), u32)>;

struct Run {
    shared: Arc<Shared>,
    open: OpenCam,
    report: Arc<dyn CamReport>,
    out: watch::Sender<Option<Arc<Frame>>>,
    handle: tokio::runtime::Handle,
    cam: Kept,
    retry: Option<Instant>,
    asked_use: Option<Instant>,
    use_told: Option<(Option<String>, Option<VCamError>)>,
    director: Option<Director>,
    looks: HashMap<DeviceId, Fx>,
    models: PathBuf,
    backgrounds: Vec<PathBuf>,
    previews: HashMap<DeviceId, Instant>,
}

impl Run {
    fn run(mut self) {
        let mut last_seen: HashMap<DeviceId, (Instant, Instant)> = HashMap::new();
        let mut last_push = Instant::now();
        let mut seq = 0u64;
        while !self.shared.stop.load(Ordering::Relaxed) {
            let plan = lock(&self.shared.plan).clone();
            let idle = plan.on.is_empty();
            let wait = if idle {
                Duration::from_secs(1)
            } else if plan.on.len() > 1 {
                Duration::from_secs(1) / plan.fps.clamp(5, 60)
            } else {
                STILL_EVERY
            };
            let several = plan.on.len() > 1;
            self.handle.block_on(async {
                let _ = tokio::time::timeout(wait, async {
                    if several {
                        std::future::pending::<()>().await;
                    }
                    self.shared.wake.notified().await;
                })
                .await;
            });
            if self.shared.stop.load(Ordering::Relaxed) {
                break;
            }
            let plan = lock(&self.shared.plan).clone();
            if plan.on.is_empty() {
                if self.cam.take().is_some() || self.use_told.is_some() {
                    self.use_told = None;
                    self.director = None;
                    self.looks.clear();
                    self.out.send_replace(None);
                }
                last_seen.clear();
                continue;
            }
            self.keep_open(&plan);
            let now = Instant::now();
            seq += 1;

            // The newest picture of every phone, if there is one we have not used yet.
            let mut fresh: Vec<(DeviceId, Frame)> = Vec::new();
            let sources: Vec<(DeviceId, Option<Shot>)> = lock(&self.shared.sources)
                .iter()
                .map(|(id, rx)| (id.clone(), rx.borrow().clone()))
                .collect();
            for (id, shot) in sources {
                let (Some(shot), Some(wish)) = (shot, plan.on.get(&id)) else {
                    continue;
                };
                if last_seen.get(&id).is_some_and(|(at, _)| *at == shot.at) {
                    continue;
                }
                last_seen.insert(id.clone(), (shot.at, now));
                fresh.push((id.clone(), self.prepare(&id, &shot, wish, &plan)));
            }
            for (id, f) in &fresh {
                self.preview(id, f, now);
            }

            let out = if plan.on.len() == 1 {
                self.director = None;
                fresh.pop().map(|(_, f)| Arc::new(f))
            } else {
                Some(self.mix(&plan, fresh, now))
            };
            let alive = plan
                .on
                .keys()
                .filter_map(|id| last_seen.get(id))
                .any(|(_, at)| now.duration_since(*at) < STALE);
            let picture = if alive {
                out
            } else if now.duration_since(last_push) >= STILL_EVERY {
                let size = Size {
                    width: plan.size.0,
                    height: plan.size.1,
                };
                Some(Arc::new(reconnecting_still(size, seq)))
            } else {
                None
            };
            if let Some(p) = picture {
                last_push = now;
                self.push(&p);
                self.out.send_replace(Some(p));
            }
        }
    }

    fn prepare(&mut self, id: &DeviceId, shot: &Shot, wish: &CamWish, plan: &CamPlan) -> Frame {
        let size = Size {
            width: plan.size.0,
            height: plan.size.1,
        };
        let crop = (wish.zoom > 1.01).then(|| {
            let part = 1.0 / wish.zoom.min(5.0);
            crate::media::framing::Rect {
                x: (1.0 - part) / 2.0,
                y: (1.0 - part) / 2.0,
                w: part,
                h: part,
            }
        });
        let mut f = fit_i420(&shot.frame, shot.rotation, size, crop);
        if wish.mirror {
            mirror(&mut f);
        }
        if !wish.look.is_off() {
            if !self.looks.contains_key(id) {
                match Fx::new(&self.models, &self.backgrounds) {
                    Ok(fx) => {
                        self.looks.insert(id.clone(), fx);
                    }
                    Err(e) => log::warn!("camera look unavailable: {e}"),
                }
            }
            if let Some(fx) = self.looks.get_mut(id) {
                if let Some(text) = fx.apply(&mut f, &wish.look).downgraded_notice {
                    self.report.notice(text);
                }
            }
        }
        f
    }

    fn mix(&mut self, plan: &CamPlan, fresh: Vec<(DeviceId, Frame)>, now: Instant) -> Arc<Frame> {
        let size = Size {
            width: plan.size.0,
            height: plan.size.1,
        };
        if self.director.as_ref().is_none_or(|d| d.out_size() != size) {
            self.director = Some(Director::new(size));
        }
        let Some(d) = self.director.as_mut() else {
            return Arc::new(Frame::new_blank(size.width, size.height, 0));
        };
        d.set_sources(plan.on.keys().cloned().collect(), now);
        d.set_fade(plan.fade);
        d.set_auto(plan.auto_cut);
        d.set_pip(plan.pip.clone());
        let before = d.active_source().map(str::to_owned);
        if let Some(a) = &plan.active {
            d.cut(a, now);
        }
        for (id, f) in fresh {
            d.feed_frame(&id, f);
        }
        if plan.auto_cut {
            let levels = lock(&self.shared.levels).clone();
            for (id, v) in levels {
                d.feed_level(&id, v, now);
            }
            let after = d.active_source().map(str::to_owned);
            if let Some(a) =
                after.filter(|a| before.as_ref() != Some(a) && plan.active.as_ref() != Some(a))
            {
                lock(&self.shared.plan).active = Some(a.clone());
                self.report.cut_to(&a);
            }
        }
        d.frame(now)
    }

    fn preview(&mut self, id: &DeviceId, f: &Frame, now: Instant) {
        if !lock(&self.shared.watched).values().any(|w| w.contains(id)) {
            return;
        }
        if self
            .previews
            .get(id)
            .is_some_and(|t| now.duration_since(*t) < PREVIEW_EVERY)
        {
            return;
        }
        self.previews.insert(id.clone(), now);
        self.report.preview(i420_to_preview_rgba(id, f));
    }

    fn keep_open(&mut self, plan: &CamPlan) {
        if let Some((cam, size, fps)) = &self.cam {
            if *size == plan.size && *fps == plan.fps {
                if self
                    .asked_use
                    .is_none_or(|t| t.elapsed() > Duration::from_secs(2))
                {
                    self.asked_use = Some(Instant::now());
                    let by = cam.used_by();
                    self.tell(by, None);
                }
                return;
            }
            self.cam = None;
            self.retry = None;
        }
        if self.retry.is_some_and(|t| Instant::now() < t) {
            return;
        }
        match (self.open)(plan.size, plan.fps) {
            Ok(cam) => {
                self.cam = Some((cam, plan.size, plan.fps));
                self.retry = None;
                self.tell(None, None);
            }
            Err(e) => {
                self.retry = Some(Instant::now() + Duration::from_secs(3));
                self.tell(None, Some(e));
            }
        }
    }

    fn tell(&mut self, by: Option<String>, problem: Option<VCamError>) {
        let now = Some((by, problem));
        if self.use_told != now {
            self.use_told.clone_from(&now);
            if let Some((by, problem)) = now {
                self.report.camera_state(by, problem);
            }
        }
    }

    fn push(&mut self, f: &Frame) {
        let Some((cam, ..)) = self.cam.as_mut() else {
            return;
        };
        if let Err(e) = cam.push(&f.as_view()) {
            log::warn!("virtual camera: {e}");
            self.cam = None;
            self.retry = Some(Instant::now() + Duration::from_secs(1));
        }
    }
}

fn mirror(f: &mut Frame) {
    let w = f.width as usize;
    let cw = w.div_ceil(2);
    f.y.chunks_mut(w).for_each(<[u8]>::reverse);
    f.u.chunks_mut(cw).for_each(<[u8]>::reverse);
    f.v.chunks_mut(cw).for_each(<[u8]>::reverse);
}

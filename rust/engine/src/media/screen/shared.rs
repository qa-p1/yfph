//! Takes each screen once and shares it with everyone who looks at it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use tokio::sync::watch;

use super::{to_frame, OpenScreen, ScreenError, ScreenSource};
use crate::media::frame::Frame;
use crate::media::framing::{scale_plane, Plane, Rect};

/// More than this on the long side is made half as big.
const MOST: usize = 2_880;

#[derive(Debug, Clone, Default)]
pub enum Shown {
    #[default]
    Waiting,
    Picture(Arc<Frame>),
    Trouble(ScreenError),
}

/// One screen that is being taken. It stops when nobody holds it.
pub struct Tap {
    rx: watch::Receiver<Shown>,
    stop: Arc<AtomicBool>,
}

impl Tap {
    pub fn look(&self) -> watch::Receiver<Shown> {
        self.rx.clone()
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct Screens {
    open: OpenScreen,
    taps: Mutex<HashMap<ScreenSource, Weak<Tap>>>,
}

impl Screens {
    pub fn new(open: OpenScreen) -> Self {
        Self {
            open,
            taps: Mutex::default(),
        }
    }

    pub fn tap(&self, source: &ScreenSource) -> Arc<Tap> {
        let mut g = self.taps.lock().unwrap_or_else(|e| e.into_inner());
        g.retain(|_, t| t.strong_count() > 0);
        if let Some(t) = g.get(source).and_then(Weak::upgrade) {
            return t;
        }
        let (tx, rx) = watch::channel(Shown::Waiting);
        let stop = Arc::new(AtomicBool::new(false));
        let tap = Arc::new(Tap {
            rx,
            stop: Arc::clone(&stop),
        });
        g.insert(source.clone(), Arc::downgrade(&tap));
        let (open, source) = (Arc::clone(&self.open), source.clone());
        let spawned = std::thread::Builder::new()
            .name("screen".to_owned())
            .spawn(move || take(&open, &source, &tx, &stop));
        if let Err(e) = spawned {
            log::warn!("no thread for the screen: {e}");
        }
        tap
    }
}

fn take(open: &OpenScreen, source: &ScreenSource, tx: &watch::Sender<Shown>, stop: &AtomicBool) {
    let stopped = || stop.load(Ordering::Relaxed);
    let mut seq = 0;
    while !stopped() {
        let trouble = match open(source) {
            Err(e) => e,
            Ok(mut grab) => loop {
                if stopped() {
                    return;
                }
                let from = Instant::now();
                let mut got = None;
                let r = grab.next(Duration::from_millis(200), &mut |p| {
                    seq += 1;
                    got = to_frame(&p, MOST, seq);
                });
                if let Some(f) = got {
                    let _ = tx.send(Shown::Picture(Arc::new(f)));
                }
                if let Err(e) = r {
                    break e;
                }
                // No more than sixty pictures a second.
                if let Some(rest) = Duration::from_millis(15).checked_sub(from.elapsed()) {
                    std::thread::sleep(rest);
                }
            },
        };
        log::warn!("screen: {trouble}");
        let gone = trouble == ScreenError::Gone;
        let _ = tx.send(Shown::Trouble(trouble));
        if gone && matches!(source, ScreenSource::Window(_)) {
            return;
        }
        // A screen that changed its size or was locked comes back.
        for _ in 0..10 {
            if stopped() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// How one phone wants to see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wish {
    pub fps: u32,
    /// Points on the long side. Zero is all of them.
    pub most: u32,
    /// Only this part, for one phone of a video wall.
    pub part: Option<Rect>,
}

/// Sends a screen to one phone.
pub struct View {
    wish: watch::Sender<Wish>,
    pub source: ScreenSource,
    task: tokio::task::JoinHandle<()>,
}

impl View {
    /// `told` hears about trouble, and gets `None` when it is over.
    pub fn start(
        tap: Arc<Tap>,
        source: ScreenSource,
        wish: Wish,
        to: impl Fn(Arc<Frame>) + Send + 'static,
        mut told: impl FnMut(Option<ScreenError>) + Send + 'static,
    ) -> Self {
        let (wish, mut asked) = watch::channel(wish);
        let mut rx = tap.look();
        rx.mark_changed();
        let task = tokio::spawn(async move {
            let _tap = tap;
            let mut last: Option<Instant> = None;
            let mut trouble = false;
            loop {
                // A new wish also counts for a picture that stands still.
                let ok = tokio::select! {
                    r = rx.changed() => r.is_ok(),
                    r = asked.changed() => r.is_ok(),
                };
                if !ok {
                    return;
                }
                let every =
                    Duration::from_secs_f32(1.0 / asked.borrow().fps.clamp(5, 60) as f32 - 0.002);
                if let Some(rest) = last.and_then(|t| every.checked_sub(t.elapsed())) {
                    tokio::time::sleep(rest).await;
                }
                let now = rx.borrow_and_update().clone();
                let w = *asked.borrow_and_update();
                match now {
                    Shown::Waiting => {}
                    Shown::Trouble(e) => {
                        trouble = true;
                        told(Some(e));
                    }
                    Shown::Picture(f) => {
                        last = Some(Instant::now());
                        if std::mem::take(&mut trouble) {
                            told(None);
                        }
                        let whole = w.most == 0 || f.width.max(f.height) <= w.most;
                        if whole && w.part.is_none() {
                            to(f);
                            continue;
                        }
                        let made = tokio::task::spawn_blocking(move || {
                            Arc::new(smaller(&f, w.most, w.part))
                        });
                        if let Ok(f) = made.await {
                            to(f);
                        }
                    }
                }
            }
        });
        Self { wish, source, task }
    }

    pub fn set(&self, w: Wish) {
        self.wish.send_if_modified(|old| {
            let new = *old != w;
            *old = w;
            new
        });
    }
}

impl Drop for View {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Takes a part, and makes its long side at most `most` points long. Zero keeps the size.
pub fn smaller(f: &Frame, most: u32, part: Option<Rect>) -> Frame {
    let crop = part.unwrap_or(Rect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    });
    let (w, h) = (f.width as f32 * crop.w, f.height as f32 * crop.h);
    let by = if most == 0 {
        1.0
    } else {
        (most as f32 / w.max(h)).min(1.0)
    };
    let size = |n: f32| ((n * by).round() as u32 & !1).max(16);
    let mut out = Frame::new_blank(size(w), size(h), f.seq);
    let (sw, sh) = (f.width as usize, f.height as usize);
    let (w, h) = (out.width as usize, out.height as usize);
    for (src, dst, half) in [
        (&f.y, &mut out.y, 1),
        (&f.u, &mut out.u, 2),
        (&f.v, &mut out.v, 2),
    ] {
        let from = Plane {
            data: src,
            w: sw.div_ceil(half),
            h: sh.div_ceil(half),
        };
        let (dw, dh) = (w.div_ceil(half), h.div_ceil(half));
        scale_plane(&from, crop, dst, dw, (0, 0, dw, dh));
    }
    out
}

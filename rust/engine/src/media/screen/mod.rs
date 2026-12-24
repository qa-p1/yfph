//! Pictures of this computer's screens and windows.
//!
//! Each system has its own way: Windows Graphics Capture, ScreenCaptureKit on a Mac, X11 or the
//! portal with PipeWire on Linux. [`shared::Screens`] takes each screen once, however many look.

pub mod extra;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
pub(crate) mod macos;
pub mod shared;
#[cfg(target_os = "linux")]
pub mod wayland;
#[cfg(target_os = "windows")]
mod windows;

use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use yfph_core::model::{AppFailure, FailureCode, JsonMap};

use crate::media::frame::Frame;

/// One screen, in the coordinates of the whole desktop.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Display {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub main: bool,
}

/// One window that can be shown alone.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppWindow {
    pub id: String,
    pub title: String,
    pub app: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// What to show. An empty id is the main screen.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum ScreenSource {
    Display(String),
    Window(String),
}

impl Default for ScreenSource {
    fn default() -> Self {
        Self::Display(String::new())
    }
}

impl ScreenSource {
    /// Reads `source: {kind, id}` of a role's settings.
    pub fn of(s: &JsonMap) -> Self {
        s.get("source")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ScreenError {
    #[error("That window or screen is gone.")]
    Gone,
    #[error("Your computer has to allow yfph to record the screen.")]
    NoPermission,
    #[error("The screen could not be read: {0}")]
    Failed(String),
}

impl From<&ScreenError> for AppFailure {
    fn from(e: &ScreenError) -> Self {
        let code = match e {
            ScreenError::Gone => FailureCode::NotFound,
            ScreenError::NoPermission => FailureCode::NoPermission,
            ScreenError::Failed(_) => FailureCode::NotSupported,
        };
        AppFailure {
            message: e.to_string(),
            ..AppFailure::of(code)
        }
    }
}

/// A picture as the system gives it: blue, green, red and one spare byte for each point.
pub struct Bgra<'a> {
    pub width: usize,
    pub height: usize,
    pub stride: usize,
    pub data: &'a [u8],
}

/// One open screen or window. Used on the thread that opened it.
pub trait Grab {
    /// Waits up to `wait` for something new and hands it to `take`. False when nothing changed.
    fn next(&mut self, wait: Duration, take: &mut dyn FnMut(Bgra<'_>))
        -> Result<bool, ScreenError>;
}

pub type OpenScreen =
    Arc<dyn Fn(&ScreenSource) -> Result<Box<dyn Grab>, ScreenError> + Send + Sync>;

/// Opens a screen or window of this computer.
pub fn system_screen(s: &ScreenSource) -> Result<Box<dyn Grab>, ScreenError> {
    #[cfg(target_os = "linux")]
    {
        linux::open(s)
    }
    #[cfg(target_os = "macos")]
    {
        macos::open(s)
    }
    #[cfg(target_os = "windows")]
    {
        windows::open(s)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = s;
        Err(ScreenError::Failed("not on this system".to_owned()))
    }
}

pub fn displays() -> Vec<Display> {
    #[cfg(target_os = "linux")]
    {
        linux::displays()
    }
    #[cfg(target_os = "macos")]
    {
        macos::displays()
    }
    #[cfg(target_os = "windows")]
    {
        windows::displays()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Vec::new()
    }
}

pub fn windows() -> Vec<AppWindow> {
    #[cfg(target_os = "linux")]
    {
        linux::windows()
    }
    #[cfg(target_os = "macos")]
    {
        macos::windows()
    }
    #[cfg(target_os = "windows")]
    {
        windows::windows()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        Vec::new()
    }
}

/// Where something is on the whole desktop, every number from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Place {
    pub const ALL: Self = Self {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    };

    /// A point inside, on the whole desktop.
    pub fn at(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.x + x.clamp(0.0, 1.0) * self.w,
            self.y + y.clamp(0.0, 1.0) * self.h,
        )
    }

    /// Where a rectangle is among all screens.
    pub fn among(all: &[Display], x: i32, y: i32, w: u32, h: u32) -> Self {
        let edge = |f: fn(&Display) -> i64| all.iter().map(f);
        let left = edge(|d| i64::from(d.x)).min().unwrap_or(0) as f64;
        let top = edge(|d| i64::from(d.y)).min().unwrap_or(0) as f64;
        let right = edge(|d| i64::from(d.x) + i64::from(d.width)).max();
        let bottom = edge(|d| i64::from(d.y) + i64::from(d.height)).max();
        let (Some(right), Some(bottom)) = (right, bottom) else {
            return Self::ALL;
        };
        let (tw, th) = (
            (right as f64 - left).max(1.0),
            (bottom as f64 - top).max(1.0),
        );
        Self {
            x: (f64::from(x) - left) / tw,
            y: (f64::from(y) - top) / th,
            w: f64::from(w) / tw,
            h: f64::from(h) / th,
        }
    }
}

/// Where the source is now. Windows move, so ask again from time to time.
pub fn place_of(s: &ScreenSource) -> Option<Place> {
    let all = displays();
    #[cfg(target_os = "linux")]
    if let Some((x, y, w, h)) = wayland::place(s) {
        return Some(Place::among(&all, x, y, w, h));
    }
    match s {
        ScreenSource::Display(id) => {
            let d = pick(&all, id)?;
            Some(Place::among(&all, d.x, d.y, d.width, d.height))
        }
        ScreenSource::Window(id) => {
            let w = windows().into_iter().find(|w| w.id == *id)?;
            Some(Place::among(&all, w.x, w.y, w.width, w.height))
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::on_wayland;

/// Moves the windows of an app onto a screen. Those that are there already stay as they are.
/// Wayland lets no program do that.
pub fn bring(app: &str, screen: &ScreenSource) {
    let ScreenSource::Display(id) = screen else {
        return;
    };
    let all = displays();
    let Some(d) = all.iter().find(|d| d.id == *id) else {
        return;
    };
    for w in windows() {
        let (mid_x, mid_y) = (w.x + w.width as i32 / 2, w.y + w.height as i32 / 2);
        let there = (d.x..d.x + d.width as i32).contains(&mid_x)
            && (d.y..d.y + d.height as i32).contains(&mid_y);
        if there || !w.app.eq_ignore_ascii_case(app) {
            continue;
        }
        let (width, height) = (w.width.min(d.width), w.height.min(d.height));
        let x = d.x + (d.width - width) as i32 / 2;
        let y = d.y + (d.height - height) as i32 / 2;
        #[cfg(target_os = "windows")]
        windows::move_window(&w.id, x, y, width, height);
        #[cfg(target_os = "macos")]
        macos::move_window(&w.id, x, y, width, height);
        #[cfg(target_os = "linux")]
        linux::move_window(&w.id, x, y, width, height);
    }
}

/// How many points the source has across and down, as far as the system tells.
pub fn size_of(s: &ScreenSource) -> Option<(u32, u32)> {
    #[cfg(target_os = "linux")]
    if let Some((_, _, w, h)) = wayland::place(s) {
        return Some((w, h));
    }
    match s {
        ScreenSource::Display(id) => pick(&displays(), id).map(|d| (d.width, d.height)),
        ScreenSource::Window(id) => windows()
            .into_iter()
            .find(|w| w.id == *id)
            .map(|w| (w.width, w.height)),
    }
    .filter(|(w, h)| *w > 0 && *h > 0)
}

/// The screen with this id, or the main one when the id is empty.
fn pick<'a>(all: &'a [Display], id: &str) -> Option<&'a Display> {
    if id.is_empty() {
        all.iter().find(|d| d.main).or_else(|| all.first())
    } else {
        all.iter().find(|d| d.id == id)
    }
}

/// Everything that can be shown, for `screens.list`.
pub fn list() -> Value {
    // Wayland shows its own list, and only there the person can choose.
    #[cfg(target_os = "linux")]
    let asks = linux::on_wayland();
    #[cfg(not(target_os = "linux"))]
    let asks = false;
    serde_json::json!({ "displays": displays(), "windows": windows(), "asks": asks })
}

/// Turns a picture of the system into one the encoder takes. Pictures above `most` points on the
/// long side are made half as big, because no phone shows more.
pub fn to_frame(p: &Bgra<'_>, most: usize, seq: u64) -> Option<Frame> {
    let half = p.width.max(p.height) > most;
    let step = if half { 2 } else { 1 };
    // The encoder needs even sizes.
    let (w, h) = ((p.width / step) & !1, (p.height / step) & !1);
    if w < 2 || h < 2 || p.data.len() < p.stride * (p.height - 1) + p.width * 4 {
        return None;
    }
    let mut f = Frame::new_blank(w as u32, h as u32, seq);
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 4);
    let rows = (h / 2).div_ceil(threads) * 2;
    std::thread::scope(|s| {
        let ys = f.y.chunks_mut(rows * w);
        let us = f.u.chunks_mut(rows / 2 * (w / 2));
        let vs = f.v.chunks_mut(rows / 2 * (w / 2));
        for (n, ((y, u), v)) in ys.zip(us).zip(vs).enumerate() {
            let from = n * rows * step;
            s.spawn(move || {
                if half {
                    convert_half(p, from, w, y, u, v);
                } else {
                    convert(p, from, w, y, u, v);
                }
            });
        }
    });
    Some(f)
}

// BT.601 with the range that H.264 players expect when nothing else is said.
fn luma(b: i32, g: i32, r: i32) -> u8 {
    ((66 * r + 129 * g + 25 * b + 128 + (16 << 8)) >> 8) as u8
}

fn chroma(b: i32, g: i32, r: i32) -> (u8, u8) {
    // Sums of four points.
    (
        ((-38 * r - 74 * g + 112 * b + 512 + (128 << 10)) >> 10) as u8,
        ((112 * r - 94 * g - 18 * b + 512 + (128 << 10)) >> 10) as u8,
    )
}

fn convert(p: &Bgra<'_>, from: usize, w: usize, y: &mut [u8], u: &mut [u8], v: &mut [u8]) {
    let row = |n: usize| &p.data[n * p.stride..][..w * 4];
    for (n, two) in y.chunks_mut(w * 2).enumerate() {
        let (a, b) = (row(from + n * 2), row(from + n * 2 + 1));
        let (top, bottom) = two.split_at_mut(w);
        for (to, line) in [(top, a), (bottom, b)] {
            for (px, c) in to.iter_mut().zip(line.chunks_exact(4)) {
                *px = luma(c[0].into(), c[1].into(), c[2].into());
            }
        }
        let us = &mut u[n * (w / 2)..][..w / 2];
        let vs = &mut v[n * (w / 2)..][..w / 2];
        for (((uo, vo), c), d) in us
            .iter_mut()
            .zip(vs)
            .zip(a.chunks_exact(8))
            .zip(b.chunks_exact(8))
        {
            let sum = |i: usize| {
                i32::from(c[i]) + i32::from(c[i + 4]) + i32::from(d[i]) + i32::from(d[i + 4])
            };
            (*uo, *vo) = chroma(sum(0), sum(1), sum(2));
        }
    }
}

fn convert_half(p: &Bgra<'_>, from: usize, w: usize, y: &mut [u8], u: &mut [u8], v: &mut [u8]) {
    let h = y.len() / w;
    let mut small = vec![0u8; w * 4 * 2];
    for n in (0..h).step_by(2) {
        for k in 0..2 {
            let a = &p.data[(from + (n + k) * 2) * p.stride..][..w * 8];
            let b = &p.data[(from + (n + k) * 2 + 1) * p.stride..][..w * 8];
            for ((to, c), d) in small[k * w * 4..][..w * 4]
                .chunks_exact_mut(4)
                .zip(a.chunks_exact(8))
                .zip(b.chunks_exact(8))
            {
                for i in 0..3 {
                    let sum = u16::from(c[i])
                        + u16::from(c[i + 4])
                        + u16::from(d[i])
                        + u16::from(d[i + 4]);
                    to[i] = ((sum + 2) / 4) as u8;
                }
            }
        }
        let two = Bgra {
            width: w,
            height: 2,
            stride: w * 4,
            data: &small,
        };
        convert(
            &two,
            0,
            w,
            &mut y[n * w..][..w * 2],
            &mut u[n / 2 * (w / 2)..][..w / 2],
            &mut v[n / 2 * (w / 2)..][..w / 2],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(w: usize, h: usize, c: [u8; 4]) -> Vec<u8> {
        c.repeat(w * h)
    }

    #[test]
    fn colours_come_out_right_at_both_sizes() {
        // Pure red, green, blue and white, and what BT.601 says about them.
        for (c, want) in [
            ([0, 0, 255, 0], (82, 90, 240)),
            ([0, 255, 0, 0], (144, 54, 34)),
            ([255, 0, 0, 0], (41, 240, 110)),
            ([255, 255, 255, 0], (235, 128, 128)),
        ] {
            let data = plain(64, 40, c);
            let p = Bgra {
                width: 64,
                height: 40,
                stride: 256,
                data: &data,
            };
            for most in [64, 32] {
                let f = to_frame(&p, most, 1).expect("frame");
                assert_eq!(f.width, most as u32);
                let near = |a: u8, b: i32| (i32::from(a) - b).abs() <= 1;
                assert!(f.y.iter().all(|&v| near(v, want.0)), "{c:?} y {}", f.y[0]);
                assert!(f.u.iter().all(|&v| near(v, want.1)), "{c:?} u {}", f.u[0]);
                assert!(f.v.iter().all(|&v| near(v, want.2)), "{c:?} v {}", f.v[0]);
            }
        }
    }

    #[test]
    fn odd_sizes_lose_one_row_and_never_run_over() {
        for (w, h) in [(1367, 769), (33, 7), (2, 2), (4097, 2161)] {
            let data = plain(w, h, [10, 20, 30, 0]);
            let p = Bgra {
                width: w,
                height: h,
                stride: w * 4,
                data: &data,
            };
            let f = to_frame(&p, 2_880, 1).expect("frame");
            assert!(f.width.is_multiple_of(2) && f.height.is_multiple_of(2));
        }
        let p = Bgra {
            width: 64,
            height: 64,
            stride: 256,
            data: &[0; 100],
        };
        assert!(to_frame(&p, 2_880, 1).is_none(), "too little data");
    }

    #[test]
    fn a_point_on_the_second_screen_lands_there() {
        let d = |id: &str, x, y, width, height| Display {
            id: id.into(),
            name: id.into(),
            x,
            y,
            width,
            height,
            main: x == 0,
        };
        // The second screen is left of the main one, so it begins below zero.
        let all = [d("a", 0, 0, 2_000, 1_000), d("b", -1_000, 500, 1_000, 500)];
        let p = Place::among(&all, -1_000, 500, 1_000, 500);
        let (x, y) = p.at(0.5, 0.5);
        assert!((x * 3_000.0 - 500.0).abs() < 1e-6);
        assert!((y * 1_000.0 - 750.0).abs() < 1e-6);
        assert_eq!(pick(&all, "").map(|d| d.id.as_str()), Some("a"));
        assert!(pick(&all, "gone").is_none());
    }

    #[test]
    fn settings_name_the_source() {
        let m = |v: Value| v.as_object().cloned().unwrap_or_default();
        assert_eq!(ScreenSource::of(&JsonMap::new()), ScreenSource::default());
        assert_eq!(
            ScreenSource::of(&m(
                serde_json::json!({"source": {"kind": "window", "id": "7"}})
            )),
            ScreenSource::Window("7".into())
        );
    }
}

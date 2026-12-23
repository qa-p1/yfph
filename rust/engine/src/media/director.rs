//! Multi-camera Director: fixed-size output, 300 ms cross-fade, PiP overlay, auto-cut on voice
//! (1.2 s dominant speaker -> 4.0 s minimum hold), and automatic fallback when a source vanishes (V1).

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::media::framing::{fit_i420, Size};
use crate::media::rtc::Frame;

const FADE_DURATION: Duration = Duration::from_millis(300);
const AUTO_DOMINANCE_TIME: Duration = Duration::from_millis(1200);
const AUTO_HOLD_TIME: Duration = Duration::from_secs(4);
const AUTO_MARGIN: f32 = 0.08;
const AUTO_SPEECH_FLOOR: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pip {
    pub source: String,
    pub corner: PipCorner,
    /// Fraction of output width (e.g. 0.28).
    pub scale: f32,
}

pub struct Director {
    out_size: Size,
    sources: Vec<String>,
    frames: HashMap<String, Arc<Frame>>,
    levels: HashMap<String, f32>,
    active: Option<String>,
    prev_active: Option<String>,
    cut_at: Option<Instant>,
    pip: Option<Pip>,
    fade_enabled: bool,
    auto_cut: bool,
    /// Candidate dominant speaker and the instant they became clearly loudest.
    dominant_candidate: Option<(String, Instant)>,
    last_auto_cut: Option<Instant>,
    seq: u64,
}

impl Director {
    pub fn new(out_size: Size) -> Self {
        Self {
            out_size,
            sources: Vec::new(),
            frames: HashMap::new(),
            levels: HashMap::new(),
            active: None,
            prev_active: None,
            cut_at: None,
            pip: None,
            fade_enabled: true,
            auto_cut: false,
            dominant_candidate: None,
            last_auto_cut: None,
            seq: 0,
        }
    }

    pub fn out_size(&self) -> Size {
        self.out_size
    }

    pub fn active_source(&self) -> Option<&str> {
        self.active.as_deref()
    }

    /// Updates available source IDs; if the active source vanishes, cuts cleanly to the next available one.
    pub fn set_sources(&mut self, ids: Vec<String>, now: Instant) {
        self.sources = ids;
        self.frames.retain(|k, _| self.sources.contains(k));
        self.levels.retain(|k, _| self.sources.contains(k));

        if let Some(cur) = &self.active {
            if !self.sources.contains(cur) {
                self.active = self.sources.first().cloned();
                self.prev_active = None;
                self.cut_at = Some(now);
            }
        } else {
            self.active = self.sources.first().cloned();
        }
        if let Some(p) = &self.pip {
            if !self.sources.contains(&p.source) {
                self.pip = None;
            }
        }
    }

    pub fn cut(&mut self, id: &str, now: Instant) -> bool {
        if !self.sources.iter().any(|s| s == id) {
            return false;
        }
        if self.active.as_deref() == Some(id) {
            return true;
        }
        self.prev_active = self.active.take();
        self.active = Some(id.to_owned());
        self.cut_at = Some(now);
        true
    }

    pub fn set_pip(&mut self, pip: Option<Pip>) {
        self.pip = pip;
    }

    pub fn set_fade(&mut self, enabled: bool) {
        self.fade_enabled = enabled;
    }

    pub fn set_auto(&mut self, enabled: bool) {
        self.auto_cut = enabled;
        if !enabled {
            self.dominant_candidate = None;
        }
    }

    pub fn feed_frame(&mut self, source_id: &str, frame: Frame) {
        let fitted = fit_i420(&frame, 0, self.out_size, None);
        self.frames.insert(source_id.to_owned(), Arc::new(fitted));
    }

    /// Feeds latest mic RMS level (0..1) for `source_id` and evaluates auto-cut rules:
    /// requires one speaker to be clearly louder than all others for >= 1.2 s, and holds each
    /// automatic cut for >= 4.0 s. Two people talking at once never trigger a flip!
    pub fn feed_level(&mut self, source_id: &str, rms: f32, now: Instant) {
        self.levels
            .insert(source_id.to_owned(), rms.clamp(0.0, 1.0));
        if !self.auto_cut || self.sources.len() < 2 {
            return;
        }
        if let Some(last) = self.last_auto_cut {
            if now.duration_since(last) < AUTO_HOLD_TIME {
                self.dominant_candidate = None;
                return;
            }
        }

        // Find top two loudest sources.
        let mut ranked: Vec<(&str, f32)> = self
            .sources
            .iter()
            .map(|id| (id.as_str(), self.levels.get(id).copied().unwrap_or(0.0)))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));

        let (top_id, top_v) = ranked[0];
        let second_v = ranked.get(1).map_or(0.0, |&(_, v)| v);
        let clear_winner = top_v >= AUTO_SPEECH_FLOOR && (top_v - second_v) >= AUTO_MARGIN;

        if !clear_winner || self.active.as_deref() == Some(top_id) {
            self.dominant_candidate = None;
            return;
        }

        match &self.dominant_candidate {
            Some((cand, since)) if cand == top_id => {
                if now.duration_since(*since) >= AUTO_DOMINANCE_TIME {
                    let target = cand.clone();
                    self.cut(&target, now);
                    self.last_auto_cut = Some(now);
                    self.dominant_candidate = None;
                }
            }
            _ => {
                self.dominant_candidate = Some((top_id.to_owned(), now));
            }
        }
    }

    /// Produces the current composited fixed-size output [`Frame`] (with optional 300 ms fade and PiP).
    pub fn frame(&mut self, now: Instant) -> Arc<Frame> {
        self.seq += 1;
        let base = self
            .active
            .as_deref()
            .and_then(|id| self.frames.get(id))
            .cloned()
            .unwrap_or_else(|| {
                Arc::new(Frame::new_blank(
                    self.out_size.width,
                    self.out_size.height,
                    self.seq,
                ))
            });

        let mut out = (*base).clone();
        out.seq = self.seq;

        // 300 ms linear cross-fade from previous camera.
        if self.fade_enabled {
            if let (Some(prev_id), Some(cut_at)) = (&self.prev_active, self.cut_at) {
                let elapsed = now.duration_since(cut_at);
                if elapsed < FADE_DURATION {
                    if let Some(prev) = self.frames.get(prev_id) {
                        let t = elapsed.as_secs_f32() / FADE_DURATION.as_secs_f32();
                        let a = (t.clamp(0.0, 1.0) * 255.0).round() as u16;
                        let inv = 255 - a;
                        for (dst, &src) in out.y.iter_mut().zip(prev.y.iter()) {
                            *dst = ((*dst as u16 * a + src as u16 * inv) / 255) as u8;
                        }
                        for (dst, &src) in out.u.iter_mut().zip(prev.u.iter()) {
                            *dst = ((*dst as u16 * a + src as u16 * inv) / 255) as u8;
                        }
                        for (dst, &src) in out.v.iter_mut().zip(prev.v.iter()) {
                            *dst = ((*dst as u16 * a + src as u16 * inv) / 255) as u8;
                        }
                    }
                } else {
                    self.prev_active = None;
                }
            }
        }

        // Optional Picture-in-Picture corner overlay.
        if let Some(pip) = &self.pip {
            if self.active.as_deref() != Some(pip.source.as_str()) {
                if let Some(pip_src) = self.frames.get(&pip.source) {
                    composite_pip(&mut out, pip_src, pip.corner, pip.scale);
                }
            }
        }

        Arc::new(out)
    }
}

fn composite_pip(dst: &mut Frame, src: &Frame, corner: PipCorner, scale: f32) {
    let sc = scale.clamp(0.15, 0.45);
    let pw = ((dst.width as f32 * sc) as usize / 2 * 2).max(16);
    let ph = ((dst.height as f32 * sc) as usize / 2 * 2).max(16);
    let margin = ((dst.width as usize) / 40 / 2 * 2).max(8);
    let dw = dst.width as usize;
    let dh = dst.height as usize;

    let (x0, y0) = match corner {
        PipCorner::TopLeft => (margin, margin),
        PipCorner::TopRight => (dw.saturating_sub(pw + margin), margin),
        PipCorner::BottomLeft => (margin, dh.saturating_sub(ph + margin)),
        PipCorner::BottomRight => (
            dw.saturating_sub(pw + margin),
            dh.saturating_sub(ph + margin),
        ),
    };

    let sw = src.width as usize;
    let sh = src.height as usize;
    let duv_w = dw.div_ceil(2);
    let suv_w = sw.div_ceil(2);

    for py in 0..ph {
        let oy = y0 + py;
        if oy >= dh {
            break;
        }
        let sy = (py * sh) / ph;
        for px in 0..pw {
            let ox = x0 + px;
            if ox >= dw {
                break;
            }
            let sx = (px * sw) / pw;
            dst.y[oy * dw + ox] = src.y[sy * sw + sx];
            if oy.is_multiple_of(2) && ox.is_multiple_of(2) {
                let d_uv = (oy / 2) * duv_w + (ox / 2);
                let s_uv = (sy / 2) * suv_w + (sx / 2);
                dst.u[d_uv] = src.u[s_uv];
                dst.v[d_uv] = src.v[s_uv];
            }
        }
    }
}

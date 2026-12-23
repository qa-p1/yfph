//! Drawing tablet pen input with pressure, tilt, eraser, aspect-preserving area mapping, and link-drop lift (D5).

pub mod linux;
pub mod macos;
pub mod windows;

use serde::{Deserialize, Serialize};

/// Pen packet sent up to 240 times per second over the data channel.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PenEvent {
    pub x: f32,
    pub y: f32,
    pub pressure: f32,
    pub tilt_x: i8,
    pub tilt_y: i8,
    pub eraser: bool,
    pub hover: bool,
    pub down: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PenRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub trait PenSink: Send {
    fn pen(&mut self, e: &PenEvent, area: PenRect);
}

/// Maps normalized tablet coordinates `(x, y)` into `target` while preserving the tablet's
/// physical aspect ratio so circles drawn on the phone never stretch into ovals on an ultrawide monitor.
pub fn map_aspect_preserving(x: f32, y: f32, tablet_aspect: f32, target: PenRect) -> (f32, f32) {
    let target_aspect = (target.w / target.h.max(1.0)).max(0.01);
    let ta = tablet_aspect.max(0.01);
    let (draw_w, draw_h, ox, oy) = if ta > target_aspect {
        let w = target.w;
        let h = target.w / ta;
        (w, h, target.x, target.y + (target.h - h) * 0.5)
    } else {
        let h = target.h;
        let w = target.h * ta;
        (w, h, target.x + (target.w - w) * 0.5, target.y)
    };
    (
        ox + x.clamp(0.0, 1.0) * draw_w,
        oy + y.clamp(0.0, 1.0) * draw_h,
    )
}

/// Wraps a `PenSink` and guarantees lifting the pen if the peer link drops or the Draw role stops.
pub struct PenSession<S: PenSink> {
    sink: S,
    area: PenRect,
    last: Option<PenEvent>,
}

impl<S: PenSink> PenSession<S> {
    pub fn new(sink: S, area: PenRect) -> Self {
        Self {
            sink,
            area,
            last: None,
        }
    }

    pub fn sink(&self) -> &S {
        &self.sink
    }

    pub fn feed(&mut self, e: PenEvent) {
        self.last = Some(e);
        self.sink.pen(&e, self.area);
    }

    /// Always lifts the pen cleanly when the link drops so no stroke drags forever.
    pub fn on_link_lost(&mut self) {
        if let Some(prev) = self.last {
            if prev.down || prev.pressure > 0.0 || prev.hover {
                let lifted = PenEvent {
                    pressure: 0.0,
                    down: false,
                    hover: false,
                    ..prev
                };
                self.last = Some(lifted);
                self.sink.pen(&lifted, self.area);
            }
        }
    }
}

/// In-memory recording pen sink for tests.
#[derive(Default)]
pub struct RecordingPenSink {
    pub events: Vec<(PenEvent, PenRect)>,
}

impl PenSink for RecordingPenSink {
    fn pen(&mut self, e: &PenEvent, area: PenRect) {
        self.events.push((*e, area));
    }
}

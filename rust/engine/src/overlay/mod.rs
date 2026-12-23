//! Click-through presentation overlay (G3): Laser, Spotlight, Magnify, Ink.

pub mod linux;
pub mod macos;
pub mod windows;

use serde::{Deserialize, Serialize};

/// Presentation overlay modes from G3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverlayKind {
    Laser,
    Spotlight,
    Magnify,
    Ink,
}

/// Active overlay visual state sent to the OS window layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OverlayState {
    pub visible: bool,
    pub kind: Option<OverlayKind>,
    pub x: f32,
    pub y: f32,
    pub ink_points: Vec<(f32, f32)>,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            visible: false,
            kind: None,
            x: 0.5,
            y: 0.5,
            ink_points: Vec::new(),
        }
    }
}

/// Platform click-through overlay backend.
pub trait OverlayBackend: Send {
    fn supported(&self) -> bool;
    fn apply(&mut self, state: &OverlayState);
}

/// In-memory recording overlay backend used in tests and headless systems.
#[derive(Default)]
pub struct RecordingOverlayBackend {
    pub supported: bool,
    pub history: Vec<OverlayState>,
}

impl RecordingOverlayBackend {
    pub fn new(supported: bool) -> Self {
        Self {
            supported,
            history: Vec::new(),
        }
    }
}

impl OverlayBackend for RecordingOverlayBackend {
    fn supported(&self) -> bool {
        self.supported
    }

    fn apply(&mut self, state: &OverlayState) {
        self.history.push(state.clone());
    }
}

/// High-level presentation overlay controller (`show`, `move_to`, `clear`).
pub struct Overlay<B: OverlayBackend> {
    backend: B,
    state: OverlayState,
}

impl<B: OverlayBackend> Overlay<B> {
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            state: OverlayState::default(),
        }
    }

    pub fn supported(&self) -> bool {
        self.backend.supported()
    }

    pub fn state(&self) -> &OverlayState {
        &self.state
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn show(&mut self, kind: OverlayKind) {
        if !self.backend.supported() {
            return;
        }
        self.state.visible = true;
        self.state.kind = Some(kind);
        if kind != OverlayKind::Ink {
            self.state.ink_points.clear();
        }
        self.backend.apply(&self.state);
    }

    pub fn move_to(&mut self, x: f32, y: f32) {
        if !self.state.visible {
            return;
        }
        self.state.x = x.clamp(0.0, 1.0);
        self.state.y = y.clamp(0.0, 1.0);
        if self.state.kind == Some(OverlayKind::Ink) {
            self.state.ink_points.push((self.state.x, self.state.y));
        }
        self.backend.apply(&self.state);
    }

    pub fn clear(&mut self) {
        if !self.state.visible && self.state.ink_points.is_empty() {
            return;
        }
        self.state.visible = false;
        self.state.kind = None;
        self.state.ink_points.clear();
        self.backend.apply(&self.state);
    }

    /// Always clears overlay when the Slides role stops or the peer link drops.
    pub fn on_role_stopped(&mut self) {
        self.clear();
    }

    pub fn on_link_lost(&mut self) {
        self.clear();
    }
}

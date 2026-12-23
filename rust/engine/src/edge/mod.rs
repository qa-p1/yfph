//! Multi-computer edge handoff (P3): one keyboard and mouse seamlessly crossing a screen edge.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::input::InputSink;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScreenEdge {
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlTarget {
    Local,
    Remote { computer_id: String },
}

/// Manages pushing against a screen edge for 200 ms to hand keyboard & mouse to another paired computer,
/// and guarantees instant return + `release_all()` on `Ctrl+Alt+Home`, link loss, or peer sleep.
pub struct EdgeHandoff<L: InputSink, R: InputSink> {
    pub edge: ScreenEdge,
    pub peer_id: String,
    pub push_delay: Duration,
    target: ControlTarget,
    push_started: Option<Instant>,
    local: L,
    remote: R,
}

impl<L: InputSink, R: InputSink> EdgeHandoff<L, R> {
    pub fn new(edge: ScreenEdge, peer_id: impl Into<String>, local: L, remote: R) -> Self {
        Self {
            edge,
            peer_id: peer_id.into(),
            push_delay: Duration::from_millis(200),
            target: ControlTarget::Local,
            push_started: None,
            local,
            remote,
        }
    }

    pub fn target(&self) -> &ControlTarget {
        &self.target
    }

    pub fn local(&self) -> &L {
        &self.local
    }

    pub fn remote(&self) -> &R {
        &self.remote
    }

    /// Feeds pointer edge push state. Crossing to the peer requires pushing continuously for 200 ms.
    pub fn feed_edge_push(&mut self, pushing_edge: bool, now: Instant) -> bool {
        if !pushing_edge {
            self.push_started = None;
            return false;
        }
        if matches!(self.target, ControlTarget::Remote { .. }) {
            return false;
        }
        let start = *self.push_started.get_or_insert(now);
        if now.duration_since(start) >= self.push_delay {
            // Release all held local keys/buttons before handing off so nothing sticks on local PC.
            self.local.release_all();
            self.target = ControlTarget::Remote {
                computer_id: self.peer_id.clone(),
            };
            self.push_started = None;
            return true;
        }
        false
    }

    /// Routes a key event to whichever computer currently owns input.
    /// `Ctrl+Alt+Home` (`ctrl=true, alt=true, hid=0x4A`) immediately returns control to local.
    pub fn send_key(&mut self, hid: u16, down: bool, ctrl: bool, alt: bool) {
        if down && ctrl && alt && hid == 0x4A {
            self.return_local();
            return;
        }
        match self.target {
            ControlTarget::Local => self.local.key(hid, down),
            ControlTarget::Remote { .. } => self.remote.key(hid, down),
        }
    }

    pub fn send_move(&mut self, dx: f32, dy: f32) {
        match self.target {
            ControlTarget::Local => self.local.move_by(dx, dy),
            ControlTarget::Remote { .. } => self.remote.move_by(dx, dy),
        }
    }

    /// Immediately brings pointer & keyboard back locally and releases all keys on both computers.
    pub fn return_local(&mut self) {
        self.remote.release_all();
        self.local.release_all();
        self.target = ControlTarget::Local;
        self.push_started = None;
    }

    pub fn on_link_lost(&mut self) {
        self.return_local();
    }

    pub fn on_peer_slept(&mut self) {
        self.return_local();
    }
}

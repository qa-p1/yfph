//! Front-application detection, per-app shortcut lookup, and audio mixer (C4, A4).

pub mod front;
pub mod mixer;
pub mod shortcuts;

pub use front::{current_front_app, FrontApp};
pub use mixer::{AppVolume, Mixer, MixerRateLimiter};
pub use shortcuts::{AppShortcuts, Shortcuts};

//! Front-application detection, per-app shortcut lookup, audio mixer, slides, and power (C4, A4, G3, K3).

pub mod front;
pub mod mixer;
pub mod power;
pub mod privacy;
pub mod shortcuts;
pub mod slides;

pub use front::{current_front_app, FrontApp};
pub use mixer::{AppVolume, Mixer, MixerRateLimiter};
pub use shortcuts::{AppShortcuts, Shortcuts};
pub use slides::SlideInfo;

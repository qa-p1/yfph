//! Front-application detection and per-app keyboard shortcut lookup (C4).

pub mod front;
pub mod shortcuts;

pub use front::{current_front_app, FrontApp};
pub use shortcuts::{AppShortcuts, Shortcuts};

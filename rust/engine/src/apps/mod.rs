//! Front-application detection, per-app shortcut lookup, audio mixer, slides, and power (C4, A4, G3, K3).

pub mod audio;
pub mod field;
pub mod front;
pub mod notify;
pub mod playing;
pub mod power;
pub mod privacy;
pub mod rest;
pub mod shortcuts;
pub mod slides;
pub mod system;

pub use front::{current_front_app, FrontApp};
pub use shortcuts::{AppShortcuts, Shortcuts};
pub use slides::SlideInfo;

/// No black window flashes up on Windows when a small tool runs.
pub fn hide_window(c: &mut std::process::Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    let _ = c;
}

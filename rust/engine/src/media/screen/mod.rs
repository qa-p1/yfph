//! Screen and window capture pipeline (D2): Windows Graphics Capture, macOS ScreenCaptureKit, Linux PipeWire portal.

pub mod linux;
pub mod macos;
pub mod windows;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Capture source selected by the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ScreenSource {
    Monitor { id: String },
    Window { id: String },
}

/// Captured RGBA frame plus optional cursor overlay position.
#[derive(Debug, Clone)]
pub struct ScreenFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub cursor: Option<(u32, u32)>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ScreenError {
    #[error("That window was closed, so screen sharing stopped.")]
    WindowClosed,
    #[error("Screen capture permission is needed on your computer.")]
    NoPermission,
    #[error("Screen capture failed: {0}")]
    Failed(String),
}

/// Platform capture source trait.
pub trait ScreenCapture: Send {
    fn next_frame(&mut self) -> Result<Option<ScreenFrame>, ScreenError>;
}

/// Composites a crisp cursor crosshair/arrow directly onto the captured RGBA buffer.
pub fn draw_cursor(frame: &mut ScreenFrame) {
    let Some((cx, cy)) = frame.cursor else {
        return;
    };
    let w = frame.width;
    let h = frame.height;
    // Draw a 10x10 high-contrast white cursor pointer with a 1 px dark outline.
    for dy in 0..10u32 {
        for dx in 0..=dy {
            let x = cx + dx;
            let y = cy + dy;
            if x < w && y < h {
                let idx = ((y * w + x) * 4) as usize;
                if idx + 3 < frame.rgba.len() {
                    let is_border = dx == 0 || dx == dy || dy == 9;
                    let c = if is_border { 16u8 } else { 255u8 };
                    frame.rgba[idx] = c;
                    frame.rgba[idx + 1] = c;
                    frame.rgba[idx + 2] = c;
                    frame.rgba[idx + 3] = 255;
                }
            }
        }
    }
}

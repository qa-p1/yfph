//! What a pen on the phone does.

/// One moment of the pen. The place is on the whole desktop, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pen {
    pub x: f64,
    pub y: f64,
    /// From 0 to 1.
    pub pressure: f32,
    /// Degrees from upright, -90 to 90.
    pub tilt_x: f32,
    pub tilt_y: f32,
    pub eraser: bool,
    /// Touches the paper. A pen that is near but not down only points.
    pub down: bool,
    /// Near the paper. Not near and not down lifts it away.
    pub near: bool,
}

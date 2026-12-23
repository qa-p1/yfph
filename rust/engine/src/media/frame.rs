//! Pictures as the engine passes them around: planar I420.

/// Decoded planar I420 video frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub seq: u64,
    pub timestamp_us: u64,
}

impl Frame {
    pub fn new_blank(width: u32, height: u32, seq: u64) -> Self {
        let y_len = (width as usize) * (height as usize);
        let uv_len = ((width as usize).div_ceil(2)) * ((height as usize).div_ceil(2));
        Self {
            width,
            height,
            y: vec![16; y_len],
            u: vec![128; uv_len],
            v: vec![128; uv_len],
            seq,
            timestamp_us: 0,
        }
    }

    /// Makes a picture from red, green and blue. `color` gives one point, counted row by row.
    pub fn painted(width: u32, height: u32, color: impl Fn(usize) -> [u8; 3]) -> Self {
        let mut f = Self::new_blank(width, height, 0);
        let (w, half) = (width as usize, (width as usize).div_ceil(2));
        for (i, to) in f.y.iter_mut().enumerate() {
            let [r, g, b] = color(i).map(i32::from);
            *to = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
            let (x, y) = (i % w, i / w);
            if x % 2 == 0 && y % 2 == 0 {
                let at = y / 2 * half + x / 2;
                f.u[at] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
                f.v[at] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
            }
        }
        f
    }

    pub fn as_view(&self) -> I420View<'_> {
        let uv_w = (self.width as usize).div_ceil(2);
        I420View {
            width: self.width,
            height: self.height,
            y: &self.y,
            u: &self.u,
            v: &self.v,
            y_stride: self.width as usize,
            u_stride: uv_w,
            v_stride: uv_w,
        }
    }
}

/// Borrowed planar I420 view passed to `VCam::push`.
#[derive(Debug, Clone, Copy)]
pub struct I420View<'a> {
    pub width: u32,
    pub height: u32,
    pub y: &'a [u8],
    pub u: &'a [u8],
    pub v: &'a [u8],
    pub y_stride: usize,
    pub u_stride: usize,
    pub v_stride: usize,
}

/// A decoded picture with the way it must be turned to stand upright (0, 90, 180 or 270 clockwise).
#[derive(Debug, Clone)]
pub struct Shot {
    pub frame: std::sync::Arc<Frame>,
    pub rotation: u16,
    pub at: std::time::Instant,
}

//! Prints how long the picture steps take on this computer.
use std::time::Instant;
use yfph_engine::media::framing::{fit_i420, Size};
use yfph_engine::media::rtc::Frame;

fn main() {
    let time = |name: &str, f: &mut dyn FnMut()| {
        f();
        let t = Instant::now();
        for _ in 0..30 {
            f();
        }
        println!(
            "{name}: {:.2} ms",
            t.elapsed().as_secs_f32() * 1000.0 / 30.0
        );
    };
    let hd = Size {
        width: 1920,
        height: 1080,
    };
    let f = Frame::new_blank(1920, 1080, 0);
    let small = Frame::new_blank(1280, 720, 0);
    time("1080p turned upright", &mut || {
        std::hint::black_box(fit_i420(&f, 90, hd, None));
    });
    time("720p to 1080p", &mut || {
        std::hint::black_box(fit_i420(&small, 0, hd, None));
    });
}

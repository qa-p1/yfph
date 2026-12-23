//! M1 Virtual Camera Proof: streams a moving test pattern with an incrementing frame counter
//! into "yfph Camera" (or `--dry-run` using `RecordingCam` on headless CI machines).

use std::env;
use std::time::{Duration, Instant};

use yfph_engine::media::rtc::Frame;
use yfph_engine::vcam::{system_vcam, RecordingCam, VCam};

fn render_test_pattern(width: u32, height: u32, counter: u64) -> Frame {
    let mut f = Frame::new_blank(width, height, counter);
    let w = width as usize;
    let h = height as usize;
    let bar_x = ((counter * 8) as usize) % w;
    let bar_w = (w / 10).max(16);

    // Moving bright vertical bar + counter progress bar along the bottom.
    for y in 0..h {
        let row = y * w;
        for dx in 0..bar_w {
            let x = (bar_x + dx) % w;
            f.y[row + x] = 220;
        }
    }
    let strip_h = (h / 12).max(8);
    let fill = (((counter % 100) as usize) * w) / 100;
    for y in (h - strip_h)..h {
        let row = y * w;
        for x in 0..fill {
            f.y[row + x] = 190;
        }
    }
    f
}

fn main() {
    let dry_run = env::args().any(|a| a == "--dry-run");
    let frames_limit: u64 = env::args()
        .skip_while(|a| a != "--frames")
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(if dry_run { 30 } else { 300 });

    let size = (1280, 720);
    let mut cam: Box<dyn VCam> = if dry_run {
        Box::new(RecordingCam::new(size))
    } else {
        match system_vcam(size, 30) {
            Ok(c) => c,
            Err(err) => {
                eprintln!("vcam_proof: {err}");
                std::process::exit(1);
            }
        }
    };

    let t0 = Instant::now();
    for i in 1..=frames_limit {
        let frame = render_test_pattern(size.0, size.1, i);
        if let Err(err) = cam.push(&frame.as_view()) {
            eprintln!("vcam_proof push error at frame {i}: {err}");
            std::process::exit(1);
        }
        if !dry_run {
            std::thread::sleep(Duration::from_millis(33));
        }
    }
    println!(
        "vcam_proof: pushed {frames_limit} frames ({}x{}) in {:.2}s (dry_run={dry_run})",
        size.0,
        size.1,
        t0.elapsed().as_secs_f32()
    );
}

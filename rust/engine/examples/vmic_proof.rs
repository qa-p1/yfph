//! M2 Virtual Mic Proof: plays a clean 440 Hz sine tone in 10 ms blocks (48 kHz mono)
//! into "yfph Mic" (or `--dry-run` using `RecordingMic` on headless CI machines).

use std::env;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use yfph_engine::media::voice::{BLOCK_LEN, SAMPLE_RATE};
use yfph_engine::vmic::{system_vmic, RecordingMic, VMic};

fn main() {
    let dry_run = env::args().any(|a| a == "--dry-run");
    let blocks: usize = env::args()
        .skip_while(|a| a != "--blocks")
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(if dry_run { 100 } else { 500 });

    let mut mic: Box<dyn VMic> = if dry_run {
        Box::new(RecordingMic::new())
    } else {
        match system_vmic() {
            Ok(m) => m,
            Err(err) => {
                eprintln!("vmic_proof: {err}");
                std::process::exit(1);
            }
        }
    };

    let t0 = Instant::now();
    let mut phase = 0.0f32;
    let inc = TAU * 440.0 / SAMPLE_RATE as f32;
    let mut block = [0.0f32; BLOCK_LEN];

    for b in 0..blocks {
        for s in &mut block {
            *s = phase.sin() * 0.25;
            phase = (phase + inc) % TAU;
        }
        if let Err(err) = mic.push(&block) {
            eprintln!("vmic_proof push error at block {b}: {err}");
            std::process::exit(1);
        }
        if !dry_run {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    println!(
        "vmic_proof: pushed {blocks} blocks of 440 Hz tone (48 kHz mono) in {:.2}s (dry_run={dry_run})",
        t0.elapsed().as_secs_f32()
    );
}

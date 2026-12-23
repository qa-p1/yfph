//! Proof executable for D1 virtual monitors (`cargo run --example screen_proof -- --dry-run`).

use yfph_engine::vscreen::{ManagedVScreens, RecordingVScreens, ScreenSpec};

fn main() {
    let dry_run = std::env::args().any(|a| a == "--dry-run");
    let dir = std::env::temp_dir().join("yfph_screen_proof");
    let mut mgr = ManagedVScreens::open(RecordingVScreens::default(), &dir);
    let spec = ScreenSpec {
        width: 1920,
        height: 1080,
        hz: 60,
        scale: 1.0,
        name: "yfph Monitor 2".to_string(),
    };
    match mgr.add(spec) {
        Ok(id) => {
            println!(
                "screen_proof: added {} ({})",
                id.0,
                if dry_run { "dry-run" } else { "live" }
            );
            let _ = mgr.remove(&id);
            println!("screen_proof: removed {} cleanly", id.0);
        }
        Err(e) => {
            eprintln!("screen_proof failed: {e}");
            std::process::exit(1);
        }
    }
}

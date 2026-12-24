//! Shows on a real computer that taking the screen and adding one works.
//!
//! `cargo run --example screen_proof [-- --extra]` lists the screens and windows, and writes
//! `screen.png`. With `--extra` it adds a screen first and takes that one.

use std::time::{Duration, Instant};

use yfph_engine::media::screen::extra::system_extra;
use yfph_engine::media::screen::{displays, place_of, system_screen, windows, ScreenSource};

fn main() -> Result<(), String> {
    for d in displays() {
        println!("screen {d:?}");
    }
    for w in windows() {
        println!("window {w:?}");
    }
    let extra = std::env::args()
        .any(|a| a == "--extra")
        .then(|| system_extra(1_920, 1_080).map_err(|f| f.message))
        .transpose()?;
    let source = extra
        .as_ref()
        .map_or_else(ScreenSource::default, |x| x.source.clone());
    println!("takes {source:?} at {:?}", place_of(&source));
    let mut grab = system_screen(&source).map_err(|e| e.to_string())?;
    let mut saved = Ok(());
    let (mut pictures, begin) = (0, Instant::now());
    // On Wayland a person first has to say yes.
    while pictures < 60 && begin.elapsed() < Duration::from_secs(30) {
        let new = grab
            .next(Duration::from_millis(500), &mut |p| {
                if pictures > 0 {
                    return;
                }
                let rgb: Vec<u8> = (0..p.height)
                    .flat_map(|y| p.data[y * p.stride..][..p.width * 4].chunks_exact(4))
                    .flat_map(|c| [c[2], c[1], c[0]])
                    .collect();
                saved = image::save_buffer(
                    "screen.png",
                    &rgb,
                    p.width as u32,
                    p.height as u32,
                    image::ColorType::Rgb8,
                )
                .map_err(|e| e.to_string());
                println!("{} x {} points in screen.png", p.width, p.height);
            })
            .map_err(|e| e.to_string())?;
        pictures += u32::from(new);
    }
    println!("{pictures} pictures in {:?}", begin.elapsed());
    saved
}

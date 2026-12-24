//! Prints how long the picture steps take on this computer.
use std::time::{Duration, Instant};
use yfph_engine::media::codec::{VideoCodec, VideoContent, VideoDecoder, VideoEncoder};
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
    // A film with movement, as a phone sends it.
    let mut enc = VideoEncoder::new(VideoContent::Camera, 8_000_000, 30).expect("encoder");
    let film: Vec<Vec<u8>> = (0..61u64)
        .filter_map(|n| {
            let mut f = Frame::new_blank(1920, 1080, n);
            for (i, p) in f.y.iter_mut().enumerate() {
                let (x, y) = (i % 1920, i / 1920);
                *p = ((x + 7 * n as usize) ^ (y + 3 * n as usize)) as u8 / 2 + 60;
            }
            let at = Duration::from_millis(n * 33);
            enc.encode(&f, n == 0, at).expect("encodes").map(|p| p.data)
        })
        .collect();
    let mut dec = VideoDecoder::new(VideoCodec::H264).expect("decoder");
    let t = Instant::now();
    for p in &film {
        std::hint::black_box(dec.decode(p).expect("decodes"));
    }
    let ms = t.elapsed().as_secs_f32() * 1000.0 / film.len() as f32;
    let kb = film.iter().map(Vec::len).sum::<usize>() / film.len() / 1000;
    println!("1080p unpacked: {ms:.2} ms, {kb} KB a picture");
    // Listening for a baby or a dog, a second of sound at a time.
    let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/models");
    let mut ears = yfph_engine::watch::sound::SoundWatch::open(&models).expect("the model");
    let tone: Vec<f32> = (0..48_000).map(|n| (n as f32 * 0.05).sin() * 0.3).collect();
    time("a second of sound", &mut || {
        std::hint::black_box(ears.feed(&tone));
    });
}

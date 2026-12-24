//! Makes a film of single photos: a time-lapse, or a stop motion.

use std::path::{Path, PathBuf};
use std::time::Duration;

use super::film::Film;
use super::fx::blend::load_background_i420;
use super::MediaError;

/// The longer side of the film at most.
const SIDE: u32 = 3_840;

/// The size of a film whose photos have this size. Both sides are even.
pub fn film_size(w: u32, h: u32) -> (u32, u32) {
    let k = f64::from(SIDE) / f64::from(w.max(h).max(1));
    let fit = |v: u32| {
        let v = if k < 1.0 {
            (f64::from(v) * k).round() as u32
        } else {
            v
        };
        (v & !1).max(16)
    };
    (fit(w), fit(h))
}

/// Every photo is one picture of the film, so it lasts as long as their number divided by `fps`.
/// `step` hears how many are done, and ends it by saying false. Broken photos are left out.
pub fn make(
    photos: &[PathBuf],
    out: &Path,
    fps: u32,
    mut step: impl FnMut(usize) -> bool,
) -> Result<Option<Duration>, MediaError> {
    let fps = fps.clamp(1, 60);
    let Some((w, h)) = photos.iter().find_map(|p| image::image_dimensions(p).ok()) else {
        return Ok(None);
    };
    let (w, h) = film_size(w, h);
    let mut film = Film::create(out, (w, h), fps)?;
    let at = |n: u32| Duration::from_secs(u64::from(n)) / fps;
    let mut n = 0u32;
    for (i, p) in photos.iter().enumerate() {
        match load_background_i420(p, w, h) {
            Ok(f) => {
                film.push(&f, 0, at(n))?;
                n += 1;
            }
            Err(e) => log::warn!("a photo is left out: {e}"),
        }
        if !step(i + 1) {
            film.finish(at(n))?;
            let _ = std::fs::remove_file(out);
            return Ok(None);
        }
    }
    Ok(film.finish(at(n))?.map(|_| at(n)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_film_is_as_long_as_its_photos_divided_by_the_speed() {
        let dir = std::env::temp_dir().join(format!("yfph_lapse_{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let mut photos = Vec::new();
        for n in 0..24u8 {
            let p = dir.join(format!("{n}.jpg"));
            image::RgbImage::from_pixel(301, 401, image::Rgb([n * 10, 90, 200 - n * 5]))
                .save(&p)
                .expect("photo");
            photos.push(p);
        }
        std::fs::write(&photos[5], b"broken").expect("write");
        let out = dir.join("film.mp4");
        let mut seen = 0;
        let long = make(&photos, &out, 12, |n| {
            seen = n;
            true
        })
        .expect("film")
        .expect("photos");
        assert_eq!(seen, 24);
        assert_eq!(long, Duration::from_secs(23) / 12);
        let file = std::fs::File::open(&out).expect("open");
        let size = file.metadata().expect("size").len();
        let r = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).expect("mp4");
        assert!(r.duration().abs_diff(long) < Duration::from_millis(40));
        let t = r.tracks().values().next().expect("track");
        assert_eq!((t.width(), t.height(), t.sample_count()), (300, 400, 23));

        // Stopped half way, nothing is left.
        let half = dir.join("half.mp4");
        assert_eq!(make(&photos, &half, 12, |n| n < 5).expect("stopped"), None);
        assert!(!half.exists());
        assert_eq!(make(&[], &half, 12, |_| true).expect("none"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sizes_are_even_and_not_too_large() {
        assert_eq!(film_size(4_000, 3_000), (3_840, 2_880));
        assert_eq!(film_size(2_160, 3_840), (2_160, 3_840));
        assert_eq!(film_size(641, 481), (640, 480));
    }
}

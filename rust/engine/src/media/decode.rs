//! Reads sound files: mp3, m4a, ogg, flac and wav.

use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

const RATE: f64 = 48_000.0;

/// The whole file at 48 kHz with one channel. Stops with a message after `max_secs`.
pub fn load_mono(path: &Path, max_secs: u32) -> Result<Vec<f32>, String> {
    let mut mono: Vec<f32> = Vec::new();
    let rate = decode(path, max_secs, |part, channels| {
        mono.extend(
            part.chunks(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
    })?;
    Ok(resample(&mono, f64::from(rate)))
}

/// Gives the samples of a file part by part, with all channels in turn. Returns their speed.
pub fn decode(
    path: &Path,
    max_secs: u32,
    mut take: impl FnMut(&[f32], usize),
) -> Result<u32, String> {
    let bad = || "yfph cannot read that file. Try mp3, m4a, ogg, flac or wav.".to_owned();
    let file = std::fs::File::open(path).map_err(|_| "That sound file is gone.".to_owned())?;
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| bad())?
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(bad)?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| bad())?;
    let mut rate = track.codec_params.sample_rate.unwrap_or(48_000);
    let mut frames = 0;
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != id {
            continue;
        }
        let got = match decoder.decode(&packet) {
            Ok(got) => got,
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *got.spec();
        rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let mut samples = SampleBuffer::<f32>::new(got.capacity() as u64, spec);
        samples.copy_interleaved_ref(got);
        frames += samples.samples().len() / channels;
        take(samples.samples(), channels);
        if frames > (rate as usize) * max_secs as usize {
            return Err(format!("Sounds can be {} minutes at most.", max_secs / 60));
        }
    }
    if frames == 0 {
        return Err(bad());
    }
    Ok(rate)
}

/// To 48 kHz, with a curve through four points, so that high tones stay clean.
fn resample(from: &[f32], rate: f64) -> Vec<f32> {
    if (rate - RATE).abs() < 1.0 {
        return from.to_vec();
    }
    let step = rate / RATE;
    let at = |i: isize| from[i.clamp(0, from.len() as isize - 1) as usize];
    (0..(from.len() as f64 / step) as usize)
        .map(|n| {
            let p = n as f64 * step;
            let i = p as isize;
            let t = (p - i as f64) as f32;
            let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
            b + 0.5
                * t
                * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wav_of_32_khz_keeps_its_length_and_tone() {
        let dir = std::env::temp_dir().join(format!("yfph-decode-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.wav");
        let mut raw = Vec::new();
        let data: Vec<u8> = (0..32_000)
            .flat_map(|i| {
                let v = (f64::from(i) * 440.0 * std::f64::consts::TAU / 32_000.0).sin();
                ((v * 16_000.0) as i16).to_le_bytes()
            })
            .collect();
        raw.extend(b"RIFF");
        raw.extend((36 + data.len() as u32).to_le_bytes());
        raw.extend(b"WAVEfmt ");
        raw.extend(16u32.to_le_bytes());
        raw.extend(1u16.to_le_bytes());
        raw.extend(1u16.to_le_bytes());
        raw.extend(32_000u32.to_le_bytes());
        raw.extend(64_000u32.to_le_bytes());
        raw.extend(2u16.to_le_bytes());
        raw.extend(16u16.to_le_bytes());
        raw.extend(b"data");
        raw.extend((data.len() as u32).to_le_bytes());
        raw.extend(&data);
        std::fs::write(&file, raw).unwrap();
        let got = load_mono(&file, 60).unwrap();
        assert!((got.len() as i64 - 48_000).abs() < 100, "{}", got.len());
        let turns = got.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((438..=441).contains(&turns), "{turns}");
        std::fs::write(&file, b"no sound at all").unwrap();
        assert!(load_mono(&file, 60).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

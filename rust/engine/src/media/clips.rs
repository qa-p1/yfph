//! Soundboard clip bank and real-time mixer with dual call/local volumes, 12 dB voice ducking,
//! 30 ms fade-out stop, and <= 0.98 limiter (A2).

use std::collections::HashMap;
use std::path::Path;

use crate::media::voice::{BLOCK_LEN, SAMPLE_RATE};

const MAX_CLIP_SAMPLES: usize = (SAMPLE_RATE as usize) * 300; // 5 minutes max
const STOP_FADE_SAMPLES: usize = (SAMPLE_RATE as usize * 30) / 1000; // 30 ms fade = 1440 samples
const DUCK_GAIN_12DB: f32 = 0.251_188_64; // 10^(-12/20)

#[derive(Debug, Clone)]
struct ActiveClip {
    id: String,
    pos: usize,
    call_vol: f32,
    me_vol: f32,
    fading_rem: Option<usize>,
}

/// Manages loaded soundboard clips and mixes up to 16 simultaneous clips into call + monitor buses.
pub struct Clips {
    library: HashMap<String, Vec<f32>>,
    active: Vec<ActiveClip>,
    pub call_volume: f32,
    pub me_volume: f32,
    pub duck_voice: bool,
}

impl Default for Clips {
    fn default() -> Self {
        Self::new()
    }
}

impl Clips {
    pub fn new() -> Self {
        Self {
            library: HashMap::new(),
            active: Vec::new(),
            call_volume: 0.7,
            me_volume: 0.4,
            duck_voice: true,
        }
    }

    /// Loads a PCM WAV file (16-bit/32-bit float, mono or stereo) into the bank with clean errors.
    pub fn load_file(&mut self, id: &str, path: &Path) -> Result<(), String> {
        let raw = std::fs::read(path)
            .map_err(|_| format!("Could not open sound clip '{}'.", path.display()))?;
        let samples = decode_wav_mono_48k(&raw)?;
        self.library.insert(id.to_owned(), samples);
        Ok(())
    }

    /// Inserts pre-decoded 48 kHz mono samples directly (handy for tests and synthesized clips).
    pub fn insert_samples(&mut self, id: &str, samples: Vec<f32>) -> Result<(), String> {
        if samples.is_empty() {
            return Err("Sound clip is empty.".to_owned());
        }
        if samples.len() > MAX_CLIP_SAMPLES {
            return Err("Sound clips must be 5 minutes or shorter.".to_owned());
        }
        self.library.insert(id.to_owned(), samples);
        Ok(())
    }

    pub fn play(&mut self, id: &str) -> Result<(), String> {
        if !self.library.contains_key(id) {
            return Err(format!("Sound clip '{id}' was not found."));
        }
        self.active.push(ActiveClip {
            id: id.to_owned(),
            pos: 0,
            call_vol: self.call_volume.clamp(0.0, 1.0),
            me_vol: self.me_volume.clamp(0.0, 1.0),
            fading_rem: None,
        });
        Ok(())
    }

    /// Begins a smooth 30 ms fade-out across every playing clip.
    pub fn stop_all(&mut self) {
        for clip in &mut self.active {
            if clip.fading_rem.is_none() {
                clip.fading_rem = Some(STOP_FADE_SAMPLES);
            }
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Mixes active soundboard clips into `voice` (sent to call) and `me` (local headphones),
    /// ducking `voice` by 12 dB when `duck_voice` is enabled and limiting both outputs <= 0.98.
    pub fn mix(&mut self, voice: &mut [f32; BLOCK_LEN], me: &mut [f32; BLOCK_LEN]) {
        if self.active.is_empty() {
            return;
        }
        let duck = if self.duck_voice { DUCK_GAIN_12DB } else { 1.0 };
        for s in voice.iter_mut() {
            *s *= duck;
        }

        let mut finished = Vec::new();
        for (idx, clip) in self.active.iter_mut().enumerate() {
            let Some(samples) = self.library.get(&clip.id) else {
                finished.push(idx);
                continue;
            };
            for i in 0..BLOCK_LEN {
                if clip.pos >= samples.len() {
                    finished.push(idx);
                    break;
                }
                let fade = match clip.fading_rem {
                    Some(0) => {
                        finished.push(idx);
                        break;
                    }
                    Some(rem) => {
                        clip.fading_rem = Some(rem - 1);
                        rem as f32 / STOP_FADE_SAMPLES as f32
                    }
                    None => 1.0,
                };
                let s = samples[clip.pos] * fade;
                voice[i] += s * clip.call_vol;
                me[i] += s * clip.me_vol;
                clip.pos += 1;
            }
        }

        finished.sort_unstable();
        finished.dedup();
        for idx in finished.into_iter().rev() {
            if idx < self.active.len() {
                self.active.remove(idx);
            }
        }

        for s in voice.iter_mut().chain(me.iter_mut()) {
            if s.abs() > 0.85 {
                let sign = s.signum();
                let over = (s.abs() - 0.85) / 0.13;
                *s = sign * (0.85 + 0.13 * over.tanh());
            }
            *s = s.clamp(-0.98, 0.98);
        }
    }
}

/// Decodes standard RIFF/WAVE PCM (16-bit int or 32-bit float) to 48 kHz mono `Vec<f32>`.
pub fn decode_wav_mono_48k(raw: &[u8]) -> Result<Vec<f32>, String> {
    if raw.len() < 44 || &raw[0..4] != b"RIFF" || &raw[8..12] != b"WAVE" {
        return Err("That audio file could not be read as WAV.".to_owned());
    }
    let mut pos = 12usize;
    let mut fmt_code = 0u16;
    let mut channels = 0u16;
    let mut rate = 0u32;
    let mut bits = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= raw.len() {
        let tag = &raw[pos..pos + 4];
        let size =
            u32::from_le_bytes([raw[pos + 4], raw[pos + 5], raw[pos + 6], raw[pos + 7]]) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(size).min(raw.len());
        if tag == b"fmt " && body_end - body_start >= 16 {
            let b = &raw[body_start..body_end];
            fmt_code = u16::from_le_bytes([b[0], b[1]]);
            channels = u16::from_le_bytes([b[2], b[3]]);
            rate = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
            bits = u16::from_le_bytes([b[14], b[15]]);
        } else if tag == b"data" {
            data_slice = Some(&raw[body_start..body_end]);
        }
        pos = body_end + (size % 2);
    }

    let data = data_slice.ok_or_else(|| "Sound clip has no audio data.".to_owned())?;
    if channels == 0 || rate == 0 {
        return Err("Sound clip header is incomplete.".to_owned());
    }

    let mut mono = Vec::new();
    match (fmt_code, bits) {
        (1, 16) => {
            let frame_bytes = (channels as usize) * 2;
            for chunk in data.chunks_exact(frame_bytes) {
                let mut acc = 0.0f32;
                for ch in 0..channels as usize {
                    let s = i16::from_le_bytes([chunk[ch * 2], chunk[ch * 2 + 1]]);
                    acc += s as f32 / 32768.0;
                }
                mono.push(acc / channels as f32);
            }
        }
        (3, 32) => {
            let frame_bytes = (channels as usize) * 4;
            for chunk in data.chunks_exact(frame_bytes) {
                let mut acc = 0.0f32;
                for ch in 0..channels as usize {
                    let off = ch * 4;
                    let s = f32::from_le_bytes([
                        chunk[off],
                        chunk[off + 1],
                        chunk[off + 2],
                        chunk[off + 3],
                    ]);
                    acc += s;
                }
                mono.push(acc / channels as f32);
            }
        }
        _ => return Err("Unsupported WAV format (use 16-bit PCM or 32-bit float).".to_owned()),
    }

    if mono.is_empty() {
        return Err("Sound clip contains no samples.".to_owned());
    }

    // Linear resample to 48 kHz if needed.
    let out = if rate == SAMPLE_RATE {
        mono
    } else {
        let out_len = ((mono.len() as u64 * SAMPLE_RATE as u64) / rate as u64).max(1) as usize;
        if out_len > MAX_CLIP_SAMPLES {
            return Err("Sound clips must be 5 minutes or shorter.".to_owned());
        }
        let ratio = mono.len() as f64 / out_len as f64;
        (0..out_len)
            .map(|i| {
                let p = i as f64 * ratio;
                let idx = (p.floor() as usize).min(mono.len() - 1);
                let next = (idx + 1).min(mono.len() - 1);
                let t = (p - idx as f64) as f32;
                mono[idx] * (1.0 - t) + mono[next] * t
            })
            .collect()
    };

    if out.len() > MAX_CLIP_SAMPLES {
        return Err("Sound clips must be 5 minutes or shorter.".to_owned());
    }
    Ok(out)
}

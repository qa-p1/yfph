//! The soundboard: up to 5 minutes per sound, volumes for the call and for yourself, and your voice
//! lowered by 12 dB while something plays.

use std::collections::HashMap;
use std::sync::Arc;

use crate::media::voice::{BLOCK_LEN, SAMPLE_RATE};

const MAX_CLIP_SAMPLES: usize = (SAMPLE_RATE as usize) * 300; // 5 minutes max
const STOP_FADE_SAMPLES: usize = (SAMPLE_RATE as usize * 30) / 1000; // 30 ms fade = 1440 samples
const DUCK_GAIN_12DB: f32 = 0.251_188_64; // 10^(-12/20)

#[derive(Debug, Clone)]
struct ActiveClip {
    id: String,
    samples: Arc<Vec<f32>>,
    pos: usize,
    gain: f32,
    looped: bool,
    /// Not in the call, and as loud for yourself as it is.
    here: bool,
    fading_rem: Option<usize>,
}

/// Holds the sounds of the soundboard and mixes those that play into the call and for yourself.
pub struct Clips {
    library: HashMap<String, Arc<Vec<f32>>>,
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

    pub fn has(&self, id: &str) -> bool {
        self.library.contains_key(id)
    }

    pub fn forget(&mut self, id: &str) {
        self.library.remove(id);
    }

    /// Takes a sound of 48 kHz with one channel.
    pub fn insert_samples(&mut self, id: &str, samples: Vec<f32>) -> Result<(), String> {
        if samples.is_empty() {
            return Err("There is no sound in that file.".to_owned());
        }
        if samples.len() > MAX_CLIP_SAMPLES {
            return Err("Sounds can be 5 minutes at most.".to_owned());
        }
        self.library.insert(id.to_owned(), Arc::new(samples));
        Ok(())
    }

    /// Starts a sound from its beginning, also when it plays already.
    pub fn play(&mut self, id: &str, gain: f32, looped: bool) -> Result<(), String> {
        let samples = self
            .library
            .get(id)
            .cloned()
            .ok_or_else(|| "That sound is gone.".to_owned())?;
        self.stop(id);
        self.active.push(ActiveClip {
            id: id.to_owned(),
            samples,
            pos: 0,
            gain: gain.clamp(0.0, 2.0),
            looped,
            here: false,
            fading_rem: None,
        });
        Ok(())
    }

    /// Plays a sound for yourself only.
    pub fn play_here(&mut self, id: &str) -> Result<(), String> {
        self.play(id, 1.0, false)?;
        if let Some(c) = self.active.last_mut() {
            c.here = true;
        }
        Ok(())
    }

    /// Fades out quickly instead of cutting, which would click.
    pub fn stop(&mut self, id: &str) {
        for clip in self.active.iter_mut().filter(|c| c.id == id) {
            clip.fading_rem.get_or_insert(STOP_FADE_SAMPLES);
        }
    }

    pub fn stop_all(&mut self) {
        for clip in &mut self.active {
            clip.fading_rem.get_or_insert(STOP_FADE_SAMPLES);
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// What plays and how far it is, from 0 to 1.
    pub fn playing(&self) -> Vec<(String, f32)> {
        self.active
            .iter()
            .filter(|c| c.fading_rem.is_none() && !c.here)
            .map(|c| (c.id.clone(), c.pos as f32 / c.samples.len().max(1) as f32))
            .collect()
    }

    /// Mixes active soundboard clips into `voice` (sent to call) and `me` (local headphones),
    /// ducking `voice` by 12 dB when `duck_voice` is enabled and limiting both outputs <= 0.98.
    pub fn mix(&mut self, voice: &mut [f32; BLOCK_LEN], me: &mut [f32; BLOCK_LEN]) {
        if self.active.is_empty() {
            return;
        }
        let in_call = self.active.iter().any(|c| !c.here);
        let duck = if self.duck_voice && in_call {
            DUCK_GAIN_12DB
        } else {
            1.0
        };
        for s in voice.iter_mut() {
            *s *= duck;
        }

        let (call, own) = (
            self.call_volume.clamp(0.0, 1.0),
            self.me_volume.clamp(0.0, 1.0),
        );
        self.active.retain_mut(|clip| {
            for i in 0..BLOCK_LEN {
                if clip.pos >= clip.samples.len() {
                    if !clip.looped {
                        return false;
                    }
                    clip.pos = 0;
                }
                let fade = match &mut clip.fading_rem {
                    Some(0) => return false,
                    Some(rem) => {
                        *rem -= 1;
                        *rem as f32 / STOP_FADE_SAMPLES as f32
                    }
                    None => 1.0,
                };
                let s = clip.samples[clip.pos] * clip.gain * fade;
                voice[i] += if clip.here { 0.0 } else { s * call };
                me[i] += if clip.here { s } else { s * own };
                clip.pos += 1;
            }
            true
        });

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

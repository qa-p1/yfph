//! Plays what a function makes, with as little delay as the sound card allows.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use super::RATE;

/// Fills interleaved stereo at 48 kHz.
pub type Fill = Box<dyn FnMut(&mut [f32]) + Send>;

/// Sound that plays until it is dropped.
pub struct Playing {
    stop: Arc<AtomicBool>,
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn play(fill: Fill) -> Result<Playing, String> {
    let stop = Arc::new(AtomicBool::new(false));
    let s = Arc::clone(&stop);
    let (tx, rx) = std::sync::mpsc::channel();
    // Sound handles may not move between threads.
    let thread = std::thread::Builder::new().name("pads".to_owned());
    let spawned = thread.spawn(move || match open(fill) {
        Ok(stream) => {
            let _ = tx.send(Ok(()));
            while !s.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(40));
            }
            drop(stream);
        }
        Err(e) => {
            let _ = tx.send(Err(e));
        }
    });
    let failed = "The speakers of this computer did not open.";
    spawned.map_err(|_| failed)?;
    rx.recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|_| Err(failed.to_owned()))?;
    Ok(Playing { stop })
}

/// From 48 kHz to the speed of the sound card, with a curve through four points.
struct Turn {
    fill: Fill,
    step: f64,
    at: f64,
    last: [[f32; 2]; 4],
    block: Vec<f32>,
    used: usize,
}

impl Turn {
    fn new(fill: Fill, rate: f64) -> Self {
        Self {
            fill,
            step: f64::from(RATE) / rate,
            at: 0.0,
            last: [[0.0; 2]; 4],
            block: vec![0.0; 128 * 2],
            used: 128 * 2,
        }
    }

    fn next(&mut self) -> [f32; 2] {
        while self.at >= 1.0 {
            self.at -= 1.0;
            if self.used >= self.block.len() {
                (self.fill)(&mut self.block);
                self.used = 0;
            }
            self.last.rotate_left(1);
            self.last[3] = [self.block[self.used], self.block[self.used + 1]];
            self.used += 2;
        }
        let t = self.at as f32;
        self.at += self.step;
        let [a, b, c, d] = self.last;
        std::array::from_fn(|i| {
            let (a, b, c, d) = (a[i], b[i], c[i], d[i]);
            b + 0.5
                * t
                * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        })
    }
}

fn open(fill: Fill) -> Result<cpal::Stream, String> {
    let why = |e: cpal::Error| {
        log::info!("pads: {e}");
        "The speakers of this computer did not open.".to_owned()
    };
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("This computer has no speakers.")?;
    let default = device.default_output_config().map_err(why)?;
    let channels = usize::from(default.channels()).max(1);
    // Notes should sound at once. Not every sound card can do a small block.
    let small = match default.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => {
            cpal::BufferSize::Fixed(256u32.clamp(*min, (*max).max(*min)))
        }
        cpal::SupportedBufferSize::Unknown => cpal::BufferSize::Default,
    };
    let turn = Arc::new(std::sync::Mutex::new(Turn::new(
        fill,
        f64::from(default.sample_rate()),
    )));
    let start = |buffer_size| {
        let turn = Arc::clone(&turn);
        let cfg = cpal::StreamConfig {
            channels: default.channels(),
            sample_rate: default.sample_rate(),
            buffer_size,
        };
        let stream = device.build_output_stream(
            cfg,
            move |out: &mut [f32], _| {
                let mut g = turn.lock().unwrap_or_else(|e| e.into_inner());
                for frame in out.chunks_mut(channels) {
                    let [l, r] = g.next();
                    frame.fill(0.0);
                    if let [a, b, ..] = frame {
                        (*a, *b) = (l, r);
                    } else if let [a] = frame {
                        *a = (l + r) * 0.5;
                    }
                }
            },
            |e| log::warn!("pads: {e}"),
            None,
        )?;
        stream.play()?;
        Ok(stream)
    };
    start(small)
        .or_else(|_| start(cpal::BufferSize::Default))
        .map_err(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_keeps_its_pitch_on_a_sound_card_with_another_speed() {
        let mut n = 0u32;
        let tone = move |out: &mut [f32]| {
            for f in out.chunks_mut(2) {
                let v = (n as f32 * 1_000.0 / RATE * std::f32::consts::TAU).sin();
                f.fill(v);
                n += 1;
            }
        };
        let mut t = Turn::new(Box::new(tone), 44_100.0);
        let pcm: Vec<f32> = (0..44_100).map(|_| t.next()[0]).collect();
        let ups = pcm.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((995..=1_001).contains(&ups), "{ups}");
        assert!(pcm.iter().all(|v| v.abs() <= 1.01));
    }
}

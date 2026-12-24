//! What the speakers play, on Windows and macOS: the output device is opened for recording.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::media::loopback::Loopback;
use crate::media::MediaError;

/// More than this would only be delay.
const MOST: usize = 48_000 * 2 / 5;

#[derive(Default)]
struct Shared {
    waiting: Mutex<VecDeque<f32>>,
    ended: AtomicBool,
    stop: AtomicBool,
}

pub struct DeviceLoopback {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// Any number of channels at any rate to stereo at 48 kHz.
struct Convert {
    channels: usize,
    step: f64,
    at: f64,
    last: [f32; 2],
}

impl Convert {
    fn new(channels: u16, rate: u32) -> Self {
        Self {
            channels: usize::from(channels).max(1),
            step: f64::from(rate) / 48_000.0,
            at: 0.0,
            last: [0.0; 2],
        }
    }

    fn push(&mut self, data: &[f32], out: &mut VecDeque<f32>) {
        for f in data.chunks_exact(self.channels) {
            let now = [f[0], *f.get(1).unwrap_or(&f[0])];
            while self.at < 1.0 {
                let t = self.at as f32;
                out.push_back(self.last[0] + (now[0] - self.last[0]) * t);
                out.push_back(self.last[1] + (now[1] - self.last[1]) * t);
                self.at += self.step;
            }
            self.at -= 1.0;
            self.last = now;
        }
        while out.len() > MOST {
            out.pop_front();
        }
    }
}

fn speakers() -> Result<cpal::Device, MediaError> {
    cpal::default_host()
        .default_output_device()
        .ok_or_else(|| MediaError::Io("this computer has no speakers".to_owned()))
}

fn build(shared: &Arc<Shared>, device: &cpal::Device) -> Result<cpal::Stream, MediaError> {
    let io = |e: cpal::Error| MediaError::Io(e.to_string());
    let cfg = device.default_output_config().map_err(io)?;
    let mut convert = Convert::new(cfg.channels(), cfg.sample_rate());
    let (data, err) = (Arc::clone(shared), Arc::clone(shared));
    let cfg = cpal::StreamConfig {
        channels: cfg.channels(),
        sample_rate: cfg.sample_rate(),
        buffer_size: cpal::BufferSize::Default,
    };
    let stream = device
        .build_input_stream(
            cfg,
            move |pcm: &[f32], _| {
                let mut w = data.waiting.lock().unwrap_or_else(|e| e.into_inner());
                convert.push(pcm, &mut w);
            },
            move |e| {
                log::warn!("computer sound: {e}");
                err.ended.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(io)?;
    stream.play().map_err(io)?;
    Ok(stream)
}

impl DeviceLoopback {
    pub fn open() -> Result<Self, MediaError> {
        let shared = Arc::new(Shared::default());
        let s = Arc::clone(&shared);
        let (tx, rx) = std::sync::mpsc::channel();
        // Sound handles may not move to another thread on every system.
        let thread = std::thread::spawn(move || {
            let opened = speakers().and_then(|d| Ok((build(&s, &d)?, d.id().ok())));
            let (stream, id) = match opened {
                Ok(v) => {
                    let _ = tx.send(Ok(()));
                    v
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let mut looked = Instant::now();
            while !s.stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                if looked.elapsed() > Duration::from_secs(2) {
                    looked = Instant::now();
                    // Someone plugged in headphones: the sound is on another device now.
                    if speakers().ok().and_then(|d| d.id().ok()) != id {
                        s.ended.store(true, Ordering::Relaxed);
                    }
                }
            }
            drop(stream);
        });
        rx.recv()
            .unwrap_or_else(|_| Err(MediaError::Io("the speakers did not open".to_owned())))?;
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }
}

impl Loopback for DeviceLoopback {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        let mut w = self
            .shared
            .waiting
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let n = w.len().min(out.len()) & !1;
        for (o, v) in out.iter_mut().zip(w.drain(..n)) {
            *o = v;
        }
        n
    }

    fn ended(&self) -> bool {
        self.shared.ended.load(Ordering::Relaxed)
    }
}

impl Drop for DeviceLoopback {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_rates_and_channels_become_stereo_at_48k() {
        let mut out = VecDeque::new();
        let mut c = Convert::new(6, 44_100);
        c.push(&[0.5, -0.5, 0.0, 0.0, 0.0, 0.0].repeat(4_410), &mut out);
        assert!((out.len() as i64 - 9_600).abs() <= 4, "{}", out.len());
        assert!((out[100] - 0.5).abs() < 1e-6 && (out[101] + 0.5).abs() < 1e-6);
        let mut mono = VecDeque::new();
        Convert::new(1, 48_000).push(&[0.25; 480], &mut mono);
        assert_eq!(mono.len(), 960);
        assert_eq!(mono[701], 0.25);
    }
}

//! Plays sound on this computer: the soundboard for yourself, and a phone's sound.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::media::voice::DriftBuffer;
use crate::media::MediaError;

struct Waiting {
    left: DriftBuffer,
    right: DriftBuffer,
}

/// The default speakers. Opens on its own thread, because sound handles may not move.
pub struct Speaker {
    waiting: Arc<Mutex<Waiting>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Speaker {
    pub fn open() -> Result<Self, MediaError> {
        let waiting = Arc::new(Mutex::new(Waiting {
            left: DriftBuffer::new(30),
            right: DriftBuffer::new(30),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (w, s) = (Arc::clone(&waiting), Arc::clone(&stop));
        let thread = std::thread::spawn(move || match build(w) {
            Ok(stream) => {
                let _ = ready_tx.send(Ok(()));
                while !s.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        });
        ready_rx
            .recv()
            .unwrap_or_else(|_| Err(MediaError::Io("the speakers did not open".to_owned())))?;
        Ok(Self {
            waiting,
            stop,
            thread: Some(thread),
        })
    }

    pub fn push_mono(&self, pcm: &[f32]) {
        let mut w = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        w.left.push(pcm);
        w.right.push(pcm);
    }

    /// Interleaved, left first.
    pub fn push_stereo(&self, pcm: &[f32]) {
        let left: Vec<f32> = pcm.iter().step_by(2).copied().collect();
        let right: Vec<f32> = pcm.iter().skip(1).step_by(2).copied().collect();
        let mut w = self.waiting.lock().unwrap_or_else(|e| e.into_inner());
        w.left.push(&left);
        w.right.push(&right);
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn build(waiting: Arc<Mutex<Waiting>>) -> Result<cpal::Stream, MediaError> {
    let io = |e: cpal::Error| MediaError::Io(e.to_string());
    let device = cpal::default_host()
        .default_output_device()
        .ok_or_else(|| MediaError::Io("this computer has no speakers".to_owned()))?;
    let default = device.default_output_config().map_err(io)?;
    let channels = usize::from(default.channels()).max(1);
    let step = 48_000.0 / f64::from(default.sample_rate());
    let cfg = cpal::StreamConfig {
        channels: default.channels(),
        sample_rate: default.sample_rate(),
        buffer_size: cpal::BufferSize::Default,
    };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    let stream = device
        .build_output_stream(
            cfg,
            move |out: &mut [f32], _| {
                let n = out.len() / channels;
                l.resize(n, 0.0);
                r.resize(n, 0.0);
                {
                    let mut w = waiting.lock().unwrap_or_else(|e| e.into_inner());
                    w.left.pull_at(&mut l, step);
                    w.right.pull_at(&mut r, step);
                }
                for (i, frame) in out.chunks_mut(channels).enumerate() {
                    if channels == 1 {
                        frame[0] = (l[i] + r[i]) * 0.5;
                    } else {
                        frame.fill(0.0);
                        frame[0] = l[i];
                        frame[1] = r[i];
                    }
                }
            },
            |e| log::warn!("speakers: {e}"),
            None,
        )
        .map_err(io)?;
    stream.play().map_err(io)?;
    Ok(stream)
}

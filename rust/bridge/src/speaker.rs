//! This phone as one of several speakers. The computer sends pieces of sound with their time, and the
//! phone's sound system asks for what is heard at the moment that it plays next.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use yfph_core::clock::InTime;

/// The one that is heard.
static HERE: Mutex<Option<Arc<Speaker>>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Makes `s` the one that the sound system asks, or none.
pub fn set_here(s: Option<Arc<Speaker>>) {
    let old = std::mem::replace(&mut *lock(&HERE), s);
    if let Some(o) = old {
        o.turn(false);
    }
    if let Some(n) = lock(&HERE).as_ref() {
        n.turn(true);
    }
}

/// Left and right in turn, from the time `when` of this phone's clock on.
pub fn fill_here(out: &mut [f32], when: f64, rate: f64) {
    match lock(&HERE).clone() {
        Some(s) => s.fill(out, when, rate),
        None => out.fill(0.0),
    }
}

#[derive(Default)]
pub struct Speaker(Mutex<Option<InTime>>);

impl Speaker {
    pub fn turn(&self, on: bool) {
        *lock(&self.0) = on.then(InTime::default);
    }

    pub fn is_on(&self) -> bool {
        lock(&self.0).is_some()
    }

    /// `pcm` as the message `snd` has it. `offset`: how far the computer's clock is ahead.
    pub fn hear(&self, at: f64, pcm: &str, offset: f64) {
        let Ok(raw) = STANDARD.decode(pcm) else {
            return;
        };
        let v: Vec<f32> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
            .collect();
        if let Some(p) = lock(&self.0).as_mut() {
            p.hear(at, &v, offset);
        }
    }

    pub fn fill(&self, out: &mut [f32], when: f64, rate: f64) {
        match lock(&self.0).as_mut() {
            Some(p) => p.fill(out, when, rate),
            None => out.fill(0.0),
        }
    }
}

/// The sound system of an iPhone. On Android `InTimeSpeaker.kt` does this, because its own way to play
/// also works on old phones.
#[cfg(target_os = "ios")]
pub mod system {
    use std::sync::mpsc::{channel, Sender};
    use std::sync::Mutex;

    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use yfph_core::clock::now_ms;

    static STOP: Mutex<Option<Sender<()>>> = Mutex::new(None);

    pub fn start() -> Result<(), String> {
        stop();
        let (stop, wait) = channel::<()>();
        let (told, answer) = channel();
        // A stream stays on the thread that made it.
        std::thread::spawn(move || match open() {
            Ok(s) => {
                let _ = told.send(Ok(()));
                let _ = wait.recv();
                drop(s);
            }
            Err(e) => {
                let _ = told.send(Err(e));
            }
        });
        *super::lock(&STOP) = Some(stop);
        answer.recv().unwrap_or_else(|e| Err(e.to_string()))
    }

    pub fn stop() {
        *super::lock(&STOP) = None;
    }

    fn open() -> Result<cpal::Stream, String> {
        let dev = cpal::default_host()
            .default_output_device()
            .ok_or("no speaker")?;
        let c = dev.default_output_config().map_err(|e| e.to_string())?;
        let (rate, many) = (f64::from(c.sample_rate()), c.channels() as usize);
        let mut both = Vec::new();
        let stream = dev
            .build_output_stream(
                c.config(),
                move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let t = info.timestamp();
                    let later = t.playback.duration_since(t.callback).as_secs_f64() * 1_000.0;
                    both.resize(out.len() / many.max(1) * 2, 0.0);
                    super::fill_here(&mut both, now_ms() + later, rate);
                    for (o, b) in out.chunks_mut(many.max(1)).zip(both.as_chunks::<2>().0) {
                        for (i, v) in o.iter_mut().enumerate() {
                            *v = b[i % 2];
                        }
                    }
                },
                |e| log::warn!("speaker: {e}"),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(stream)
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni_sys::{jclass, jdouble, jint, jobject, JNIEnv};
    use yfph_core::clock::now_ms;

    /// `InTimeSpeaker.fill(buffer, frames, laterMs, rate)`: fills a direct buffer of floats with what is heard in
    /// `later` milliseconds.
    #[no_mangle]
    pub extern "system" fn Java_io_github_qap1_yfph_InTimeSpeaker_fill(
        env: *mut JNIEnv,
        _class: jclass,
        buffer: jobject,
        frames: jint,
        later: jdouble,
        rate: jdouble,
    ) {
        let n = usize::try_from(frames).unwrap_or(0) * 2;
        // SAFETY: Java calls this with a valid environment and a buffer that it keeps meanwhile.
        let (at, size) = unsafe {
            let f = &(**env).v1_4;
            (
                (f.GetDirectBufferAddress)(env, buffer).cast::<f32>(),
                (f.GetDirectBufferCapacity)(env, buffer),
            )
        };
        if at.is_null() || usize::try_from(size).unwrap_or(0) < n * 4 || !at.is_aligned() {
            return;
        }
        // SAFETY: the buffer is there, aligned, and as large as was checked above.
        let out = unsafe { std::slice::from_raw_parts_mut(at, n) };
        super::fill_here(out, now_ms() + later, rate);
    }
}

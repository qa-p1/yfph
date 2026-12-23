//! The microphone other apps see on Linux: a PulseAudio or PipeWire "pipe source".
//!
//! Sound goes through a small named pipe straight into the sound server. Nothing is installed, and
//! the microphone disappears with the program.

#[cfg(target_os = "linux")]
mod real {
    use std::fs::{File, OpenOptions};
    use std::io::{ErrorKind, Write};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::OpenOptionsExt;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use serde_json::Value;

    use crate::vmic::{VMic, VMicError};

    /// How other apps and our own tests find it.
    pub const SOURCE: &str = "yfph_mic";
    /// 43 ms. More would only add delay.
    const PIPE_BYTES: i32 = 8_192;

    pub struct LinuxVMic {
        module: String,
        pipe: File,
        bytes: Vec<u8>,
    }

    fn pactl(args: &[&str]) -> Option<String> {
        let out = Command::new("pactl")
            .env("LC_ALL", "C")
            .args(args)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    fn pipe_path() -> PathBuf {
        let dir =
            std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        dir.join("yfph-mic")
    }

    impl LinuxVMic {
        pub fn open() -> Result<Self, VMicError> {
            let setup = |why: &str| VMicError::NeedsSetup(why.to_owned());
            if pactl(&["info"]).is_none() {
                return Err(setup(
                    "yfph needs PipeWire or PulseAudio, and its \"pactl\" tool. Install pulseaudio-utils.",
                ));
            }
            remove_old();
            let path = pipe_path();
            let _ = std::fs::remove_file(&path);
            let file = format!("file={}", path.display());
            let module = pactl(&[
                "load-module",
                "module-pipe-source",
                &format!("source_name={SOURCE}"),
                &file,
                "format=float32le",
                "rate=48000",
                "channels=1",
                "source_properties=device.description=\"yfph\\ Mic\"device.icon_name=audio-input-microphone",
            ])
            .ok_or_else(|| setup("Your sound system refused the yfph microphone."))?;
            // The sound server makes the pipe a moment later.
            let until = Instant::now() + Duration::from_secs(2);
            let pipe = loop {
                let got = OpenOptions::new()
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&path);
                match got {
                    Ok(f) => break f,
                    Err(_) if Instant::now() < until => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(e) => {
                        let _ = pactl(&["unload-module", &module]);
                        return Err(VMicError::Audio(e.to_string()));
                    }
                }
            };
            // SAFETY: the descriptor is open and belongs to `pipe`.
            unsafe {
                libc::fcntl(pipe.as_raw_fd(), libc::F_SETPIPE_SZ, PIPE_BYTES);
            }
            Ok(Self {
                module,
                pipe,
                bytes: Vec::with_capacity(480 * 4),
            })
        }
    }

    /// Takes away a microphone that a crashed run left behind.
    fn remove_old() {
        for line in pactl(&["list", "short", "modules"])
            .unwrap_or_default()
            .lines()
        {
            if line.contains(SOURCE) {
                if let Some(id) = line.split_whitespace().next() {
                    let _ = pactl(&["unload-module", id]);
                }
            }
        }
    }

    impl VMic for LinuxVMic {
        fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError> {
            self.bytes.clear();
            for &s in mono_48k {
                self.bytes.extend_from_slice(&s.to_le_bytes());
            }
            match self.pipe.write(&self.bytes) {
                Ok(_) => Ok(()),
                // The pipe is full: this block is late already, so it is left out.
                Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(()),
                Err(e) => Err(VMicError::Audio(e.to_string())),
            }
        }
    }

    impl Drop for LinuxVMic {
        fn drop(&mut self) {
            let _ = pactl(&["unload-module", &self.module]);
            let _ = std::fs::remove_file(pipe_path());
        }
    }

    /// Any other app records something.
    pub fn anyone_records() -> bool {
        pactl(&["-f", "json", "list", "source-outputs"])
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| {
                let all = v.as_array()?;
                Some(all.iter().any(|o| {
                    let p = |k: &str| {
                        o.get("properties")
                            .and_then(|p| p.get(k))
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                    };
                    // Loops between sound cards and the level bars of a mixer are no recording.
                    !p("application.name").is_empty()
                        && !p("application.name").to_lowercase().starts_with("yfph")
                        && p("media.name") != "Peak detect"
                }))
            })
            .unwrap_or(false)
    }

    /// The app that records from our microphone now.
    pub fn used_by() -> Option<String> {
        let list = |what: &str| -> Option<Value> {
            serde_json::from_str(&pactl(&["-f", "json", "list", what])?).ok()
        };
        let ours = list("sources")?.as_array()?.iter().find_map(|s| {
            (s.get("name")?.as_str()? == SOURCE)
                .then(|| s.get("index").and_then(Value::as_u64))
                .flatten()
        })?;
        list("source-outputs")?.as_array()?.iter().find_map(|o| {
            if o.get("source")?.as_u64()? != ours {
                return None;
            }
            let p = o.get("properties")?;
            let name = [
                "application.name",
                "application.process.binary",
                "media.name",
            ]
            .iter()
            .find_map(|k| p.get(k).and_then(Value::as_str))?;
            Some(crate::apps::privacy::nice(name))
        })
    }
}

#[cfg(target_os = "linux")]
pub use real::{anyone_records, used_by, LinuxVMic, SOURCE};

//! What the speakers play, on Linux: the monitor of the sound output, through PulseAudio or
//! PipeWire.
//!
//! For "PC stays silent" yfph adds an output that goes nowhere and makes it the default. Muting the
//! real one would mute its monitor too.

use std::io::Read;
use std::process::{Child, Command, Stdio};

use crate::apps::audio::tool;
use crate::media::loopback::Loopback;
use crate::media::MediaError;

const SILENT: &str = "yfph_silent";

pub struct LinuxLoopback {
    parec: Child,
    _silent: Option<Silent>,
}

fn pactl(args: &[&str]) -> Result<String, MediaError> {
    tool("pactl", args).map_err(MediaError::Io)
}

/// Takes away silent outputs a crash left behind.
pub fn tidy() {
    let Ok(all) = pactl(&["list", "short", "modules"]) else {
        return;
    };
    for l in all.lines().filter(|l| l.contains(SILENT)) {
        if let Some(n) = l.split('\t').next() {
            let _ = pactl(&["unload-module", n]);
        }
    }
}

struct Silent {
    module: String,
    before: String,
}

impl Silent {
    fn start() -> Result<Self, MediaError> {
        tidy();
        let before = pactl(&["get-default-sink"])?.trim().to_owned();
        let module = pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={SILENT}"),
            "sink_properties=device.description=yfph-on-your-phone",
        ])?
        .trim()
        .to_owned();
        let me = Self { module, before };
        pactl(&["set-default-sink", SILENT])?;
        move_all(SILENT);
        Ok(me)
    }
}

impl Drop for Silent {
    fn drop(&mut self) {
        let _ = pactl(&["set-default-sink", &self.before]);
        move_all(&self.before);
        let _ = pactl(&["unload-module", &self.module]);
    }
}

/// Sound that plays already stays where it is unless it is told to move.
fn move_all(to: &str) {
    let Ok(all) = pactl(&["list", "short", "sink-inputs"]) else {
        return;
    };
    for id in all.lines().filter_map(|l| l.split('\t').next()) {
        let _ = pactl(&["move-sink-input", id, to]);
    }
}

impl LinuxLoopback {
    pub fn open(quiet: bool) -> Result<Self, MediaError> {
        let silent = quiet.then(Silent::start).transpose()?;
        let device = if quiet {
            format!("--device={SILENT}.monitor")
        } else {
            "--device=@DEFAULT_MONITOR@".to_owned()
        };
        let parec = Command::new("parec")
            .args([
                device.as_str(),
                "--rate=48000",
                "--channels=2",
                "--format=float32le",
                "--latency-msec=20",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| MediaError::Io("parec is not on this computer".to_owned()))?;
        Ok(Self {
            parec,
            _silent: silent,
        })
    }
}

impl Loopback for LinuxLoopback {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        let Some(from) = self.parec.stdout.as_mut() else {
            return 0;
        };
        let mut bytes = vec![0u8; out.len() * 4];
        // Whole pairs only, or left and right would swap.
        let mut n = 0;
        while n == 0 || n % 8 != 0 {
            match from.read(&mut bytes[n..]) {
                Ok(0) | Err(_) => return 0,
                Ok(more) => n += more,
            }
        }
        for (o, b) in out.iter_mut().zip(bytes[..n].as_chunks::<4>().0) {
            *o = f32::from_le_bytes(*b);
        }
        n / 4
    }
}

impl Drop for LinuxLoopback {
    fn drop(&mut self) {
        let _ = self.parec.kill();
        let _ = self.parec.wait();
    }
}

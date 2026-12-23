//! Linux PulseAudio/PipeWire virtual microphone (`pactl` null-sink + remap-source "yfph Mic") (M2/M6).

#[cfg(target_os = "linux")]
use std::io::Write;
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};

use crate::vmic::{VMic, VMicError};

#[cfg(target_os = "linux")]
pub struct LinuxVMic {
    null_sink_id: Option<String>,
    remap_source_id: Option<String>,
    pacat: Child,
    bytes: Vec<u8>,
}

#[cfg(target_os = "linux")]
impl LinuxVMic {
    pub fn open() -> Result<Self, VMicError> {
        // Check pactl availability.
        let ok = Command::new("pactl")
            .arg("info")
            .output()
            .is_ok_and(|o| o.status.success());
        if !ok {
            return Err(VMicError::NeedsSetup(
                "PulseAudio or PipeWire (pactl) is not running.".to_owned(),
            ));
        }

        // Clean up any stale yfph modules from a previous crash before creating fresh ones.
        unload_stale_modules();

        let sink_out = Command::new("pactl")
            .args([
                "load-module",
                "module-null-sink",
                "sink_name=yfph_out",
                "sink_properties=device.description=yfph_Out",
            ])
            .output()
            .map_err(|e| VMicError::Audio(e.to_string()))?;
        if !sink_out.status.success() {
            return Err(VMicError::NeedsSetup(
                "Could not load PulseAudio/PipeWire null sink for yfph Mic.".to_owned(),
            ));
        }
        let null_sink_id = Some(String::from_utf8_lossy(&sink_out.stdout).trim().to_owned());

        let src_out = Command::new("pactl")
            .args([
                "load-module",
                "module-remap-source",
                "master=yfph_out.monitor",
                "source_name=yfph_mic",
                "source_properties=device.description=\"yfph Mic\"",
            ])
            .output()
            .map_err(|e| VMicError::Audio(e.to_string()))?;
        if !src_out.status.success() {
            if let Some(id) = &null_sink_id {
                let _ = Command::new("pactl").args(["unload-module", id]).status();
            }
            return Err(VMicError::NeedsSetup(
                "Could not load PulseAudio/PipeWire remap source for yfph Mic.".to_owned(),
            ));
        }
        let remap_source_id = Some(String::from_utf8_lossy(&src_out.stdout).trim().to_owned());

        let pacat = Command::new("pacat")
            .args([
                "--playback",
                "--device=yfph_out",
                "--rate=48000",
                "--channels=1",
                "--format=float32le",
                "--latency-msec=20",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| VMicError::Audio(format!("Could not start pacat: {e}")))?;

        Ok(Self {
            null_sink_id,
            remap_source_id,
            pacat,
            bytes: Vec::with_capacity(480 * 4),
        })
    }
}

#[cfg(target_os = "linux")]
fn unload_stale_modules() {
    if let Ok(out) = Command::new("pactl")
        .args(["list", "short", "modules"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if line.contains("yfph_mic") || line.contains("yfph_out") {
                    if let Some(id) = line.split_whitespace().next() {
                        let _ = Command::new("pactl").args(["unload-module", id]).status();
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl VMic for LinuxVMic {
    fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError> {
        self.bytes.clear();
        for &s in mono_48k {
            self.bytes.extend_from_slice(&s.to_le_bytes());
        }
        let Some(stdin) = self.pacat.stdin.as_mut() else {
            return Err(VMicError::Audio("pacat stdin closed".to_owned()));
        };
        stdin
            .write_all(&self.bytes)
            .map_err(|e| VMicError::Audio(e.to_string()))
    }
}

#[cfg(target_os = "linux")]
impl Drop for LinuxVMic {
    fn drop(&mut self) {
        let _ = self.pacat.kill();
        let _ = self.pacat.wait();
        if let Some(id) = self.remap_source_id.take() {
            let _ = Command::new("pactl").args(["unload-module", &id]).status();
        }
        if let Some(id) = self.null_sink_id.take() {
            let _ = Command::new("pactl").args(["unload-module", &id]).status();
        }
    }
}

#[cfg(not(target_os = "linux"))]
pub struct LinuxVMic;

#[cfg(not(target_os = "linux"))]
impl LinuxVMic {
    pub fn open() -> Result<Self, VMicError> {
        Err(VMicError::NotSupported)
    }
}

#[cfg(not(target_os = "linux"))]
impl VMic for LinuxVMic {
    fn push(&mut self, _mono_48k: &[f32]) -> Result<(), VMicError> {
        Err(VMicError::NotSupported)
    }
}

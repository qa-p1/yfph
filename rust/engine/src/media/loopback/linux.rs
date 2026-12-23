//! Linux PulseAudio/PipeWire monitor source loopback capture (48 kHz stereo) (A3).

#[cfg(target_os = "linux")]
use std::io::Read;
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};

use crate::media::loopback::Loopback;
use crate::media::MediaError;

#[cfg(target_os = "linux")]
pub struct LinuxLoopback {
    parec: Child,
}

#[cfg(target_os = "linux")]
impl LinuxLoopback {
    pub fn open(_quiet: bool) -> Result<Self, MediaError> {
        let parec = Command::new("parec")
            .args([
                "--device=@DEFAULT_MONITOR@",
                "--rate=48000",
                "--channels=2",
                "--format=float32le",
                "--latency-msec=20",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| MediaError::Io(format!("Could not open monitor source via parec: {e}")))?;
        Ok(Self { parec })
    }
}

#[cfg(target_os = "linux")]
impl Loopback for LinuxLoopback {
    fn read_stereo_48k(&mut self, out: &mut [f32]) -> usize {
        let Some(stdout) = self.parec.stdout.as_mut() else {
            return 0;
        };
        let mut bytes = vec![0u8; out.len() * 4];
        match stdout.read(&mut bytes) {
            Ok(n) => {
                let count = n / 4;
                for (i, &chunk) in bytes[..count * 4].as_chunks::<4>().0.iter().enumerate() {
                    out[i] = f32::from_le_bytes(chunk);
                }
                count
            }
            Err(_) => 0,
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for LinuxLoopback {
    fn drop(&mut self) {
        let _ = self.parec.kill();
        let _ = self.parec.wait();
    }
}

#[cfg(not(target_os = "linux"))]
pub struct LinuxLoopback;

#[cfg(not(target_os = "linux"))]
impl LinuxLoopback {
    pub fn open(_quiet: bool) -> Result<Self, MediaError> {
        Err(MediaError::NotSupported("Linux loopback only".to_owned()))
    }
}

#[cfg(not(target_os = "linux"))]
impl Loopback for LinuxLoopback {
    fn read_stereo_48k(&mut self, _out: &mut [f32]) -> usize {
        0
    }
}

//! Virtual microphone setup check and Linux PulseAudio/PipeWire module helper (C4 & M2).

use yfph_core::error::CoreError;
use yfph_core::model::SetupState;

use super::Setup;

pub struct VMicSetup;

impl VMicSetup {
    pub fn system() -> Self {
        Self
    }

    #[cfg(target_os = "linux")]
    fn pactl_available() -> bool {
        std::process::Command::new("pactl")
            .arg("info")
            .output()
            .is_ok_and(|o| o.status.success())
    }
}

impl Setup for VMicSetup {
    fn id(&self) -> &'static str {
        "mic"
    }

    fn title(&self) -> &'static str {
        "yfph Mic"
    }

    fn why(&self) -> String {
        #[cfg(target_os = "linux")]
        {
            if Self::pactl_available() {
                "Ready via PulseAudio/PipeWire null-sink + remap-source (yfph Mic).".to_owned()
            } else {
                "PulseAudio or PipeWire (pactl) is needed to create yfph Mic.".to_owned()
            }
        }
        #[cfg(target_os = "macos")]
        {
            if std::path::Path::new("/Library/Audio/Plug-Ins/HAL/yfph.driver").exists() {
                "yfph.driver HAL plug-in installed.".to_owned()
            } else {
                "Install the yfph.driver AudioServerPlugIn so apps see yfph Mic.".to_owned()
            }
        }
        #[cfg(target_os = "windows")]
        {
            "Install VB-CABLE (free) and pick CABLE Output as your microphone in other apps."
                .to_owned()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            "Virtual mic not supported on this OS.".to_owned()
        }
    }

    fn state(&self) -> SetupState {
        #[cfg(target_os = "linux")]
        {
            if Self::pactl_available() {
                SetupState::Ok
            } else {
                SetupState::Needed
            }
        }
        #[cfg(target_os = "macos")]
        {
            if std::path::Path::new("/Library/Audio/Plug-Ins/HAL/yfph.driver").exists() {
                SetupState::Ok
            } else {
                SetupState::Needed
            }
        }
        #[cfg(target_os = "windows")]
        {
            SetupState::Needed
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            SetupState::Needed
        }
    }

    fn run(&self) -> Result<(), CoreError> {
        #[cfg(target_os = "linux")]
        {
            if !Self::pactl_available() {
                return Err(CoreError::NeedsSetup);
            }
            let out1 = std::process::Command::new("pactl")
                .args([
                    "load-module",
                    "module-null-sink",
                    "sink_name=yfph_out",
                    "sink_properties=device.description=yfph_Out",
                ])
                .status()
                .map_err(|_| CoreError::NeedsSetup)?;
            if !out1.success() {
                return Err(CoreError::NeedsSetup);
            }
            let out2 = std::process::Command::new("pactl")
                .args([
                    "load-module",
                    "module-remap-source",
                    "master=yfph_out.monitor",
                    "source_name=yfph_mic",
                    "source_properties=device.description=\"yfph Mic\"",
                ])
                .status()
                .map_err(|_| CoreError::NeedsSetup)?;
            if out2.success() {
                Ok(())
            } else {
                Err(CoreError::NeedsSetup)
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Err(CoreError::NeedsSetup)
        }
    }

    fn undo(&self) -> Result<(), CoreError> {
        #[cfg(target_os = "linux")]
        {
            let _ = std::process::Command::new("pactl")
                .args(["unload-module", "module-remap-source"])
                .status();
            let _ = std::process::Command::new("pactl")
                .args(["unload-module", "module-null-sink"])
                .status();
        }
        Ok(())
    }

    fn test(&self) -> Result<(), CoreError> {
        if self.state() == SetupState::Ok {
            Ok(())
        } else {
            Err(CoreError::NeedsSetup)
        }
    }
}

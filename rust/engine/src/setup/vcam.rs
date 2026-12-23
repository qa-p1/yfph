//! Virtual camera one-time setup check and Linux/Windows/macOS registration helpers (C4 & M1).

use std::path::{Path, PathBuf};

use yfph_core::error::CoreError;
use yfph_core::model::SetupState;

use super::Setup;

pub struct VCamSetup {
    root: PathBuf,
}

impl VCamSetup {
    pub fn system() -> Self {
        Self {
            root: PathBuf::from("/"),
        }
    }

    pub fn with_fake_root(root: PathBuf) -> Self {
        Self { root }
    }

    fn modprobe_conf(&self) -> PathBuf {
        self.root.join("etc/modprobe.d/yfph-vcam.conf")
    }

    fn modules_load_conf(&self) -> PathBuf {
        self.root.join("etc/modules-load.d/yfph-vcam.conf")
    }

    #[cfg(target_os = "linux")]
    fn has_linux_v4l2loopback() -> bool {
        if let Ok(entries) = std::fs::read_dir("/sys/devices/virtual/video4linux") {
            for e in entries.flatten() {
                if let Ok(name) = std::fs::read_to_string(e.path().join("name")) {
                    if name.to_lowercase().contains("yfph") {
                        return true;
                    }
                }
            }
        }
        false
    }
}

impl Setup for VCamSetup {
    fn id(&self) -> &'static str {
        "camera"
    }

    fn title(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "OBS Virtual Camera"
        }
        #[cfg(not(target_os = "macos"))]
        {
            "yfph Camera"
        }
    }

    fn why(&self) -> String {
        #[cfg(target_os = "linux")]
        {
            if Self::has_linux_v4l2loopback() {
                "yfph Camera is active via v4l2loopback (exclusive_caps=1).".to_owned()
            } else {
                "Install and load v4l2loopback with exclusive_caps=1 so Chrome, Zoom, and OBS see yfph Camera.".to_owned()
            }
        }
        #[cfg(target_os = "macos")]
        {
            if Path::new("/Library/CoreMediaIO/Plug-Ins/DAL").exists()
                || Path::new("/Applications/OBS.app").exists()
            {
                "Ready via OBS Virtual Camera extension.".to_owned()
            } else {
                "Install OBS Studio 30+ and start Virtual Camera once so apps see OBS Virtual Camera.".to_owned()
            }
        }
        #[cfg(target_os = "windows")]
        {
            "Register the yfph virtual camera COM library once (administrator approval required)."
                .to_owned()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            "Virtual camera not supported on this OS.".to_owned()
        }
    }

    fn state(&self) -> SetupState {
        if self.root != Path::new("/") {
            return if self.modprobe_conf().exists() {
                SetupState::Ok
            } else {
                SetupState::Needed
            };
        }
        #[cfg(target_os = "linux")]
        {
            if Self::has_linux_v4l2loopback() || self.modprobe_conf().exists() {
                SetupState::Ok
            } else {
                SetupState::Needed
            }
        }
        #[cfg(target_os = "macos")]
        {
            if Path::new("/Applications/OBS.app").exists() {
                SetupState::Ok
            } else {
                SetupState::Needed
            }
        }
        #[cfg(target_os = "windows")]
        {
            let dll = Path::new("yfph_vcam.dll");
            if dll.exists() {
                SetupState::Ok
            } else {
                SetupState::Needed
            }
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            SetupState::Needed
        }
    }

    fn run(&self) -> Result<(), CoreError> {
        if self.root != Path::new("/") {
            if let Some(p) = self.modprobe_conf().parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if let Some(p) = self.modules_load_conf().parent() {
                let _ = std::fs::create_dir_all(p);
            }
            std::fs::write(
                self.modprobe_conf(),
                "options v4l2loopback devices=1 exclusive_caps=1 card_label=\"yfph Camera\"\n",
            )
            .map_err(|_| CoreError::NeedsSetup)?;
            std::fs::write(self.modules_load_conf(), "v4l2loopback\n")
                .map_err(|_| CoreError::NeedsSetup)?;
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        {
            let status = std::process::Command::new("pkexec")
                .args([
                    "sh",
                    "-c",
                    "printf 'options v4l2loopback devices=1 exclusive_caps=1 card_label=\"yfph Camera\"\\n' > /etc/modprobe.d/yfph-vcam.conf && printf 'v4l2loopback\\n' > /etc/modules-load.d/yfph-vcam.conf && modprobe -r v4l2loopback 2>/dev/null || true && modprobe v4l2loopback exclusive_caps=1 card_label=\"yfph Camera\"",
                ])
                .status()
                .map_err(|_| CoreError::NeedsSetup)?;
            if status.success() {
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
        if self.root != Path::new("/") {
            let _ = std::fs::remove_file(self.modprobe_conf());
            let _ = std::fs::remove_file(self.modules_load_conf());
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        {
            let status = std::process::Command::new("pkexec")
                .args([
                    "sh",
                    "-c",
                    "rm -f /etc/modprobe.d/yfph-vcam.conf /etc/modules-load.d/yfph-vcam.conf && modprobe -r v4l2loopback 2>/dev/null || true",
                ])
                .status()
                .map_err(|_| CoreError::NeedsSetup)?;
            if status.success() {
                Ok(())
            } else {
                Err(CoreError::NeedsSetup)
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            Ok(())
        }
    }

    fn test(&self) -> Result<(), CoreError> {
        if self.state() == SetupState::Ok {
            Ok(())
        } else {
            Err(CoreError::NeedsSetup)
        }
    }
}

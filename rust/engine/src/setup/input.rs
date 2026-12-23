//! System input setup (`uinput` udev rule on Linux via one `pkexec` call, Accessibility on macOS,
//! ready out of the box on Windows) (C4).

use std::path::{Path, PathBuf};

use yfph_core::error::CoreError;
use yfph_core::model::SetupState;

use super::Setup;

pub const UDEV_RULE_REL: &str = "etc/udev/rules.d/60-yfph.rules";
pub const UDEV_RULE_LINE: &str =
    "KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\"\n";

/// Abstraction for executing privileged file installation (mockable in tests with a fake root).
pub trait PrivilegedRunner: Send + Sync {
    fn install_rule(&self, dest: &Path, content: &str) -> Result<(), CoreError>;
    fn remove_rule(&self, dest: &Path) -> Result<(), CoreError>;
}

struct SystemPkexecRunner;

impl PrivilegedRunner for SystemPkexecRunner {
    fn install_rule(&self, dest: &Path, content: &str) -> Result<(), CoreError> {
        #[cfg(target_os = "linux")]
        {
            use std::process::Command;
            let script = format!(
                "mkdir -p /etc/udev/rules.d && printf '%s' '{}' > '{}' && udevadm control --reload-rules && udevadm trigger /dev/uinput || true",
                content.replace('\'', "'\\''"),
                dest.display()
            );
            let status = Command::new("pkexec")
                .args(["sh", "-c", &script])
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
            let _ = (dest, content);
            Ok(())
        }
    }

    fn remove_rule(&self, dest: &Path) -> Result<(), CoreError> {
        #[cfg(target_os = "linux")]
        {
            use std::process::Command;
            let script = format!(
                "rm -f '{}' && udevadm control --reload-rules || true",
                dest.display()
            );
            let status = Command::new("pkexec")
                .args(["sh", "-c", &script])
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
            let _ = dest;
            Ok(())
        }
    }
}

pub struct InputSetup {
    root: PathBuf,
    runner: Box<dyn PrivilegedRunner>,
}

impl InputSetup {
    pub fn system() -> Self {
        Self {
            root: PathBuf::from("/"),
            runner: Box::new(SystemPkexecRunner),
        }
    }

    /// Creates a testable instance targeting a temporary fake root directory.
    pub fn with_fake_root(root: PathBuf, runner: Box<dyn PrivilegedRunner>) -> Self {
        Self { root, runner }
    }

    pub fn rule_path(&self) -> PathBuf {
        self.root.join(UDEV_RULE_REL)
    }
}

impl Setup for InputSetup {
    fn id(&self) -> &'static str {
        "input"
    }

    fn title(&self) -> &'static str {
        "Mouse and keyboard control"
    }

    fn why(&self) -> String {
        #[cfg(target_os = "linux")]
        {
            if self.state() == SetupState::Ok {
                "Ready via /dev/uinput".to_owned()
            } else {
                "Needs one-time /dev/uinput rule so yfph can move the pointer and type.".to_owned()
            }
        }
        #[cfg(target_os = "macos")]
        {
            if crate::input::macos::is_accessibility_trusted() {
                "Accessibility permission granted".to_owned()
            } else {
                "Allow yfph in System Settings > Privacy & Security > Accessibility.".to_owned()
            }
        }
        #[cfg(target_os = "windows")]
        {
            "Ready via Windows SendInput".to_owned()
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            "Not supported on this platform.".to_owned()
        }
    }

    fn state(&self) -> SetupState {
        #[cfg(target_os = "linux")]
        {
            if self.rule_path().exists()
                || std::fs::OpenOptions::new()
                    .write(true)
                    .open("/dev/uinput")
                    .is_ok()
            {
                SetupState::Ok
            } else {
                SetupState::Needed
            }
        }
        #[cfg(target_os = "macos")]
        {
            if crate::input::macos::is_accessibility_trusted() {
                SetupState::Ok
            } else {
                SetupState::Needed
            }
        }
        #[cfg(target_os = "windows")]
        {
            SetupState::Ok
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            SetupState::Broken
        }
    }

    fn run(&self) -> Result<(), CoreError> {
        self.runner.install_rule(&self.rule_path(), UDEV_RULE_LINE)
    }

    fn undo(&self) -> Result<(), CoreError> {
        self.runner.remove_rule(&self.rule_path())
    }

    fn test(&self) -> Result<(), CoreError> {
        if self.state() == SetupState::Ok {
            Ok(())
        } else {
            Err(CoreError::NeedsSetup)
        }
    }
}

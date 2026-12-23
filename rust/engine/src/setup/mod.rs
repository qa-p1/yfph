//! Things that a system wants to be set up once: a camera other apps can choose, a microphone, the
//! right to press keys, extra screens. Each system has its own list.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

mod try_page;

use yfph_core::model::{AppFailure, FailureCode, SetupItem, SetupState};

pub type Done = Result<(), AppFailure>;

pub trait Setup: Send + Sync {
    fn id(&self) -> &'static str;
    fn title(&self) -> &'static str;
    /// Whether it is ready, and one sentence for the person about it.
    fn look(&self) -> (SetupState, String);
    /// Sets it up. The system may ask the person. Slow: call it from a thread.
    fn run(&self) -> Done;
    fn undo(&self) -> Done;

    /// Shows that it works. The camera and the microphone are opened in the browser, as other apps
    /// open them.
    fn test(&self) -> Done {
        match self.look() {
            (SetupState::Ok, _) if matches!(self.id(), "camera" | "mic") => {
                try_page::show(self.id())
            }
            (SetupState::Ok, _) => Ok(()),
            (_, why) => Err(needed(why)),
        }
    }

    fn to_item(&self) -> SetupItem {
        let (state, why) = self.look();
        SetupItem {
            id: self.id().to_owned(),
            state,
            title: self.title().to_owned(),
            why,
        }
    }
}

/// One thing of a system's list.
struct Step {
    id: &'static str,
    title: &'static str,
    look: fn() -> (SetupState, String),
    run: fn() -> Done,
    undo: fn() -> Done,
}

impl Setup for Step {
    fn id(&self) -> &'static str {
        self.id
    }
    fn title(&self) -> &'static str {
        self.title
    }
    fn look(&self) -> (SetupState, String) {
        (self.look)()
    }
    fn run(&self) -> Done {
        (self.run)()
    }
    fn undo(&self) -> Done {
        (self.undo)()
    }
}

/// Everything this computer may want to have set up.
pub fn all_setups() -> Vec<Box<dyn Setup>> {
    #[cfg(target_os = "linux")]
    let all = linux::STEPS;
    #[cfg(target_os = "macos")]
    let all = macos::STEPS;
    #[cfg(target_os = "windows")]
    let all = windows::STEPS;
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let all: &[Step] = &[];
    all.iter()
        .map(|s| {
            Box::new(Step {
                id: s.id,
                title: s.title,
                look: s.look,
                run: s.run,
                undo: s.undo,
            }) as Box<dyn Setup>
        })
        .collect()
}

fn needed(why: impl Into<String>) -> AppFailure {
    AppFailure::new(FailureCode::NeedsSetup, why, None)
}

fn failed(why: impl Into<String>) -> AppFailure {
    AppFailure::new(FailureCode::Refused, why, None)
}

fn ready(why: &str) -> (SetupState, String) {
    (SetupState::Ok, why.to_owned())
}

fn not_yet(why: &str) -> (SetupState, String) {
    (SetupState::Needed, why.to_owned())
}

/// Opens a page or a settings panel of the system.
fn open(what: &str) -> Done {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("explorer").arg(what).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(what).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(what).spawn();
    r.map(|_| ()).map_err(|e| failed(e.to_string()))
}

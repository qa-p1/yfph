//! Keys that work in every program, also while the yfph window is closed.

#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;

use std::collections::HashMap;
use std::sync::Arc;

/// One hotkey: what it is for, in words for the system, and USB codes with 224 to 231 for Ctrl,
/// Shift, Alt and Windows or Command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Want {
    pub id: String,
    pub text: String,
    pub keys: Vec<u16>,
}

/// Called with the id of the hotkey that was pressed.
pub type Fired = Arc<dyn Fn(&str) + Send + Sync>;

pub trait Hotkeys: Send {
    /// Takes all old ones away and listens for these. Gives why one does not work, by its id.
    fn set(&mut self, all: &[Want]) -> HashMap<String, String>;
}

pub const TAKEN: &str = "Another app uses these keys.";

/// Keys split into modifiers (bit 0 Ctrl, 1 Shift, 2 Alt, 3 Windows or Command) and the one other
/// key. `None` when they cannot be a hotkey.
pub fn split(keys: &[u16]) -> Option<(u8, u16)> {
    let mut mods = 0u8;
    let mut main = None;
    for &k in keys {
        if (224..=231).contains(&k) {
            mods |= 1 << ((k - 224) % 4);
        } else if main.replace(k).is_some() {
            return None;
        }
    }
    let main = main?;
    // One letter alone, or with Shift, is typing. F1 to F24 may stand alone.
    let f = (0x3A..=0x45).contains(&main) || (0x68..=0x73).contains(&main);
    (f || mods & !2 != 0).then_some((mods, main))
}

/// Where the desktop has none.
#[cfg(not(target_os = "windows"))]
struct Nothing;

#[cfg(not(target_os = "windows"))]
impl Hotkeys for Nothing {
    fn set(&mut self, all: &[Want]) -> HashMap<String, String> {
        all.iter()
            .map(|w| {
                (
                    w.id.clone(),
                    "This system has no keys for all programs.".to_owned(),
                )
            })
            .collect()
    }
}

/// The hotkeys of this system. `program` is the engine itself.
pub fn system(fired: Fired, program: Option<std::path::PathBuf>) -> Box<dyn Hotkeys> {
    #[cfg(target_os = "windows")]
    {
        let _ = program;
        Box::new(windows::Keys::new(fired))
    }
    #[cfg(target_os = "macos")]
    {
        match program {
            Some(p) => Box::new(macos::Keys::new(fired, p)),
            None => Box::new(Nothing),
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = program;
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        if wayland {
            return Box::new(portal::Keys::new(fired));
        }
        match x11::Keys::new(fired) {
            Some(k) => Box::new(k),
            None => Box::new(Nothing),
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (fired, program);
        Box::new(Nothing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_is_no_hotkey() {
        assert_eq!(split(&[224, 226, 16]), Some((0b0101, 16)));
        assert_eq!(split(&[228, 16]), Some((0b0001, 16)));
        assert_eq!(split(&[16]), None);
        assert_eq!(split(&[225, 16]), None);
        assert_eq!(split(&[0x3A]), Some((0, 0x3A)));
        assert_eq!(split(&[224, 16, 17]), None);
        assert_eq!(split(&[224]), None);
        assert_eq!(split(&[]), None);
    }
}

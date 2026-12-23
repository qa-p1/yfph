//! What runs on this computer right now, for rules.

use std::sync::OnceLock;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::apps::Shortcuts;

/// Small letters and digits only.
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn known() -> &'static Shortcuts {
    static ALL: OnceLock<Shortcuts> = OnceLock::new();
    ALL.get_or_init(|| {
        Shortcuts::from_json(include_str!("../../../../assets/shortcuts.json")).unwrap_or_default()
    })
}

/// Whether an app that a person calls `want` is among the running programs.
///
/// Programs rarely have the name of their app: OBS Studio is `obs64`, PowerPoint is `powerpnt`.
pub fn runs(apps: &[String], want: &str) -> bool {
    let w = plain(want);
    if w.is_empty() {
        return false;
    }
    // `Firefox`, then `FirefoxWeb`, and so on.
    let mut so_far = String::new();
    let starts: Vec<String> = want
        .split_whitespace()
        .map(|word| {
            so_far.push_str(&plain(word));
            so_far.clone()
        })
        .collect();
    let names: &[&str] = match w.as_str() {
        "obsstudio" | "obs" => &["obs", "obs64", "obs32"],
        "googlechrome" | "chrome" => &["chrome", "googlechrome"],
        "microsoftedge" | "edge" => &["msedge", "microsoftedge"],
        "visualstudiocode" => &["code", "code.exe"],
        "microsoftteams" | "teams" => &["teams", "msteams", "microsoftteams"],
        "microsoftpowerpoint" | "powerpoint" => &["powerpnt", "microsoftpowerpoint"],
        "microsoftword" | "word" => &["winword", "microsoftword"],
        "microsoftexcel" | "excel" => &["excel", "microsoftexcel"],
        "adobephotoshop" | "photoshop" => &["photoshop"],
        "steam" => &["steam"],
        _ => &[],
    };
    if !names.is_empty() {
        return apps.iter().any(|a| names.contains(&plain(a).as_str()));
    }
    let of_app = known().apps.iter().find(|k| plain(&k.name) == w);
    apps.iter().any(|a| {
        let p = plain(a);
        p == w
            || (p.len() > 3 && starts.contains(&p))
            || (w.len() > 3 && p.starts_with(&w))
            || of_app.is_some_and(|k| k.match_ids.iter().any(|m| m.trim_end_matches(".exe") == a))
    })
}

/// Folders that only have games in them, and what is in there but is no game.
fn is_game(path: &str) -> bool {
    let p = path.to_lowercase().replace('\\', "/");
    let shop = [
        "/steamapps/common/",
        "/epic games/",
        "/gog games/",
        "/gog galaxy/games/",
        "/riot games/",
        "/xboxgames/",
        "/ea games/",
        "/ubisoft game launcher/games/",
        "/games/heroic/",
    ];
    let not = [
        "steamworks",
        "steamvr",
        "/proton",
        "steamlinuxruntime",
        "/launcher/",
        "riot client",
        "crashhandler",
        "crashreport",
        "easyanticheat",
    ];
    shop.iter().any(|s| p.contains(s)) && !not.iter().any(|n| p.contains(n))
}

pub struct Programs {
    sys: Option<System>,
}

impl Default for Programs {
    fn default() -> Self {
        Self {
            sys: System::new().ok(),
        }
    }
}

impl Programs {
    /// The names of all programs, and whether one of them is a game.
    pub fn now(&mut self) -> (Vec<String>, bool) {
        let Some(sys) = &mut self.sys else {
            return (Vec::new(), false);
        };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
        );
        let mut names = Vec::new();
        let mut game = false;
        for p in sys.processes().values() {
            let name = p.name().to_string_lossy().to_lowercase();
            names.push(name.trim_end_matches(".exe").to_owned());
            if let Some(exe) = p.exe().map(|e| e.to_string_lossy()) {
                game = game || is_game(&exe);
                // On a Mac the bundle has the name that people know.
                if let Some(app) = exe.split(".app/").next().filter(|a| a.len() < exe.len()) {
                    names.extend(app.rsplit('/').next().map(str::to_lowercase));
                }
            }
        }
        names.sort_unstable();
        names.dedup();
        (names, game)
    }
}

/// Another app looks through a camera of this computer, yfph's own or any other.
pub fn camera_in_use() -> bool {
    #[cfg(target_os = "windows")]
    {
        crate::apps::privacy::app_using("webcam").is_some()
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_dir("/dev").is_ok_and(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.to_string_lossy().starts_with("/dev/video"))
                .any(|p| crate::vcam::linux::who_opened(&p).is_some())
        })
    }
    #[cfg(target_os = "macos")]
    {
        mac::camera()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

/// Another app hears a microphone of this computer.
pub fn mic_in_use() -> bool {
    #[cfg(target_os = "windows")]
    {
        crate::apps::privacy::app_using("microphone").is_some()
    }
    #[cfg(target_os = "linux")]
    {
        crate::vmic::linux::anyone_records()
    }
    #[cfg(target_os = "macos")]
    {
        crate::apps::audio::mac_mic_runs()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        false
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;

    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[link(name = "CoreMediaIO", kind = "framework")]
    extern "C" {
        fn CMIOObjectGetPropertyDataSize(
            id: u32,
            a: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> i32;
        fn CMIOObjectGetPropertyData(
            id: u32,
            a: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: u32,
            used: *mut u32,
            data: *mut c_void,
        ) -> i32;
    }

    const fn code(c: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*c)
    }

    fn read(id: u32, selector: u32) -> Vec<u32> {
        let a = Address {
            selector,
            scope: code(b"glob"),
            element: 0,
        };
        let mut size = 0u32;
        // SAFETY: the address and the size outlive the call.
        let ok = unsafe { CMIOObjectGetPropertyDataSize(id, &a, 0, std::ptr::null(), &mut size) };
        if ok != 0 || size < 4 {
            return Vec::new();
        }
        let mut out = vec![0u32; size as usize / 4];
        let mut used = 0u32;
        // SAFETY: `out` has the room that the call before asked for.
        let ok = unsafe {
            CMIOObjectGetPropertyData(
                id,
                &a,
                0,
                std::ptr::null(),
                (out.len() * 4) as u32,
                &mut used,
                out.as_mut_ptr().cast(),
            )
        };
        if ok != 0 {
            return Vec::new();
        }
        out.truncate(used as usize / 4);
        out
    }

    /// Asks every camera whether it runs somewhere.
    pub fn camera() -> bool {
        read(1, code(b"dev#"))
            .into_iter()
            .any(|d| read(d, code(b"gone")).first().is_some_and(|v| *v != 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_found_under_their_program_names() {
        let on = |a: &str, want: &str| runs(&[a.to_owned()], want);
        assert!(on("zoom", "Zoom"));
        assert!(on("zoom.us", "Zoom"));
        assert!(on("obs64", "OBS Studio"));
        assert!(on("firefox", "Firefox Web Browser"));
        assert!(on("powerpnt", "PowerPoint"));
        assert!(on("spotify", "Spotify"));
        assert!(on("discord", "Discord"));
        assert!(!on("obsidian", "OBS Studio"));
        assert!(!on("code", "Codecademy"));
        assert!(!on("sh", "Shotcut"));
        assert!(!on("explorer", ""));
    }

    #[test]
    fn games_are_known_by_their_folder() {
        assert!(is_game(r"D:\SteamLibrary\steamapps\common\Hades\Hades.exe"));
        assert!(is_game(
            "/home/me/.steam/steam/steamapps/common/Celeste/Celeste"
        ));
        assert!(!is_game(
            "/home/me/.steam/steam/steamapps/common/SteamLinuxRuntime_sniper/pressure-vessel/x"
        ));
        assert!(!is_game(r"C:\Program Files\Steam\steam.exe"));
    }

    #[test]
    fn it_sees_itself() {
        let (names, _) = Programs::default().now();
        assert!(
            names.iter().any(|n| n.starts_with("yfph_engine")),
            "{names:?}"
        );
    }
}

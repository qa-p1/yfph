//! Opens things and locks, sleeps, restarts or shuts down this computer.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use super::hide_window;

type Done = Result<(), String>;

/// Starts a program that lives on without us.
fn start(mut c: Command) -> Done {
    hide_window(&mut c);
    let name = c.get_program().to_string_lossy().into_owned();
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| format!("{name} could not be started."))?;
    // Someone has to wait for it, or it stays in the list of processes after it ends.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Runs a small tool to its end.
#[allow(dead_code)]
fn run(name: &str, args: &[&str]) -> Done {
    let mut c = Command::new(name);
    c.args(args).stdin(Stdio::null());
    hide_window(&mut c);
    let out = c
        .output()
        .map_err(|_| format!("{name} is not on this computer."))?;
    if out.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        Err(if why.is_empty() {
            "The system refused.".to_owned()
        } else {
            why
        })
    }
}

/// Opens a file, a folder or a website with the app that is set for it.
pub fn open(target: &str) -> Done {
    let target = target.trim();
    if target.is_empty() {
        return Err("There is nothing to open.".to_owned());
    }
    #[cfg(target_os = "windows")]
    {
        shell_open(target)
    }
    #[cfg(target_os = "macos")]
    {
        run("open", &["--", target])
    }
    #[cfg(target_os = "linux")]
    {
        let mut c = Command::new("xdg-open");
        c.arg(target);
        start(c)
    }
}

/// Not through `cmd`: a web address with `&` in it would run as a command there.
#[cfg(target_os = "windows")]
fn shell_open(target: &str) -> Done {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide: Vec<u16> = target.encode_utf16().chain([0]).collect();
    // SAFETY: both strings end in zero and live through the call.
    let got = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        )
    };
    if got.0 as usize > 32 {
        Ok(())
    } else {
        Err(format!("Windows could not open {target}."))
    }
}

/// An app that can be opened, with what to give to [`open_app`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Installed {
    pub name: String,
    pub path: String,
}

fn walk(dir: &Path, deep: u32, found: &mut Vec<PathBuf>, wanted: &str) {
    let Ok(all) = std::fs::read_dir(dir) else {
        return;
    };
    for p in all.flatten().map(|e| e.path()) {
        if p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(wanted))
        {
            found.push(p);
        } else if deep > 0 && p.is_dir() {
            walk(&p, deep - 1, found, wanted);
        }
    }
}

/// Every app of this computer, by name.
pub fn installed() -> Vec<Installed> {
    let mut files = Vec::new();
    #[cfg(target_os = "linux")]
    let mut out: Vec<Installed> = {
        let home = std::env::var("HOME").unwrap_or_default();
        let dirs = std::env::var("XDG_DATA_DIRS")
            .unwrap_or_else(|_| "/usr/local/share:/usr/share".to_owned());
        let more = format!(
            "{home}/.local/share:{home}/.local/share/flatpak/exports/share:\
             /var/lib/flatpak/exports/share:/var/lib/snapd/desktop"
        );
        for d in dirs.split(':').chain(more.split(':')) {
            walk(&Path::new(d).join("applications"), 1, &mut files, "desktop");
        }
        files.iter().filter_map(|p| desktop_entry(p)).collect()
    };
    #[cfg(target_os = "macos")]
    let mut out: Vec<Installed> = {
        let home = std::env::var("HOME").unwrap_or_default();
        for d in [
            "/Applications",
            "/System/Applications",
            &format!("{home}/Applications"),
        ] {
            walk(Path::new(d), 1, &mut files, "app");
        }
        by_file_name(&files)
    };
    #[cfg(target_os = "windows")]
    let mut out: Vec<Installed> = {
        for v in ["ProgramData", "APPDATA"] {
            if let Some(d) = std::env::var_os(v) {
                let menu = PathBuf::from(d).join("Microsoft\\Windows\\Start Menu\\Programs");
                walk(&menu, 3, &mut files, "lnk");
            }
        }
        let mut all = by_file_name(&files);
        all.retain(|a| !a.name.to_lowercase().contains("uninstall"));
        all
    };
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name);
    out
}

#[cfg(not(target_os = "linux"))]
fn by_file_name(files: &[PathBuf]) -> Vec<Installed> {
    files
        .iter()
        .filter_map(|p| {
            Some(Installed {
                name: p.file_stem()?.to_string_lossy().into_owned(),
                path: p.to_string_lossy().into_owned(),
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn desktop_entry(p: &Path) -> Option<Installed> {
    let raw = std::fs::read_to_string(p).ok()?;
    let main = raw.split("\n[").next().unwrap_or(&raw);
    let field = |k: &str| {
        main.lines()
            .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
    };
    if field("Type") != Some("Application")
        || field("NoDisplay") == Some("true")
        || field("Hidden") == Some("true")
    {
        return None;
    }
    Some(Installed {
        name: field("Name")?.to_owned(),
        path: p.to_string_lossy().into_owned(),
    })
}

/// Opens an app by its path or, like a person would say it, by its name.
pub fn open_app(what: &str) -> Done {
    let what = what.trim();
    if what.is_empty() {
        return Err("No app was chosen.".to_owned());
    }
    let path = if Path::new(what).exists() {
        what.to_owned()
    } else {
        match find_app(&installed(), what) {
            Some(a) => a.path.clone(),
            None if cfg!(target_os = "linux") => {
                // A plain program like `krita`.
                let mut words = what.split_whitespace();
                let mut c = Command::new(words.next().unwrap_or(what));
                c.args(words);
                return start(c).map_err(|_| format!("{what} was not found on this computer."));
            }
            None => return Err(format!("{what} was not found on this computer.")),
        }
    };
    #[cfg(target_os = "linux")]
    if path.ends_with(".desktop") {
        return launch_entry(Path::new(&path));
    }
    #[cfg(target_os = "linux")]
    {
        start(Command::new(&path))
    }
    #[cfg(not(target_os = "linux"))]
    {
        open(&path)
    }
}

/// The same name first, then one that starts with it, then one that has it somewhere.
fn find_app<'a>(all: &'a [Installed], name: &str) -> Option<&'a Installed> {
    let want = name.to_lowercase();
    let low = |a: &Installed| a.name.to_lowercase();
    all.iter()
        .find(|a| low(a) == want)
        .or_else(|| all.iter().find(|a| low(a).starts_with(&want)))
        .or_else(|| all.iter().find(|a| low(a).contains(&want)))
}

#[cfg(target_os = "linux")]
fn launch_entry(p: &Path) -> Done {
    if run("gio", &["launch", &p.to_string_lossy()]).is_ok() {
        return Ok(());
    }
    // Without gio: the command of the entry, without its placeholders for files.
    let raw = std::fs::read_to_string(p).map_err(|_| "That app is gone.".to_owned())?;
    let exec = raw
        .lines()
        .find_map(|l| l.strip_prefix("Exec="))
        .ok_or("That app cannot be started.")?;
    let mut words = exec
        .split_whitespace()
        .filter(|w| !w.starts_with('%'))
        .map(|w| w.trim_matches('"'));
    let mut c = Command::new(words.next().ok_or("That app cannot be started.")?);
    c.args(words);
    start(c)
}

pub fn lock() -> Done {
    #[cfg(target_os = "windows")]
    {
        // SAFETY: no arguments.
        unsafe { windows::Win32::System::Shutdown::LockWorkStation() }
            .map_err(|_| "Windows did not lock.".to_owned())
    }
    #[cfg(target_os = "macos")]
    {
        // The same as Ctrl+Cmd+Q. Turning the display off only locks when that is set.
        run(
            "osascript",
            &[
                "-e",
                "tell application \"System Events\" to keystroke \"q\" using {control down, command down}",
            ],
        )
        .or_else(|_| run("pmset", &["displaysleepnow"]))
    }
    #[cfg(target_os = "linux")]
    {
        run("loginctl", &["lock-session"])
            .or_else(|_| run("xdg-screensaver", &["lock"]))
            .map_err(|_| "This desktop has no lock that yfph can use.".to_owned())
    }
}

pub fn sleep() -> Done {
    #[cfg(target_os = "windows")]
    {
        // SAFETY: plain call. `false` for hibernate means sleep.
        let ok = unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) };
        if ok {
            Ok(())
        } else {
            Err("Windows did not go to sleep.".to_owned())
        }
    }
    #[cfg(target_os = "macos")]
    {
        run("pmset", &["sleepnow"])
    }
    #[cfg(target_os = "linux")]
    {
        run("systemctl", &["suspend"])
    }
}

pub fn restart() -> Done {
    #[cfg(target_os = "windows")]
    {
        run("shutdown", &["/r", "/t", "0"])
    }
    #[cfg(target_os = "macos")]
    {
        run(
            "osascript",
            &["-e", "tell application \"System Events\" to restart"],
        )
    }
    #[cfg(target_os = "linux")]
    {
        run("systemctl", &["reboot"])
    }
}

pub fn shut_down() -> Done {
    #[cfg(target_os = "windows")]
    {
        run("shutdown", &["/s", "/t", "0"])
    }
    #[cfg(target_os = "macos")]
    {
        run(
            "osascript",
            &["-e", "tell application \"System Events\" to shut down"],
        )
    }
    #[cfg(target_os = "linux")]
    {
        run("systemctl", &["poweroff"])
    }
}

/// Runs a script and waits, at most a minute.
pub fn script(path: &str, args: &[String]) -> Done {
    let path = path.trim();
    if path.is_empty() {
        return Err("No script was chosen.".to_owned());
    }
    let mut c = match Path::new(path).extension().and_then(|e| e.to_str()) {
        Some("ps1") => {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path]);
            c
        }
        Some("py") => {
            let mut c = Command::new(if cfg!(windows) { "python" } else { "python3" });
            c.arg(path);
            c
        }
        _ => Command::new(path),
    };
    c.args(args).stdin(Stdio::null());
    hide_window(&mut c);
    let mut child = c
        .spawn()
        .map_err(|e| format!("The script did not start: {e}"))?;
    for _ in 0..600 {
        match child.try_wait() {
            Ok(Some(s)) if s.success() => return Ok(()),
            Ok(Some(s)) => return Err(format!("The script ended with a mistake ({s}).")),
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let _ = child.kill();
    Err("The script took longer than a minute and was stopped.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_found_the_way_people_say_it() {
        let app = |n: &str| Installed {
            name: n.to_owned(),
            path: format!("/{n}"),
        };
        let all = [app("Google Chrome"), app("Code"), app("Visual Studio Code")];
        assert_eq!(find_app(&all, "chrome").unwrap().name, "Google Chrome");
        assert_eq!(find_app(&all, "code").unwrap().name, "Code");
        assert_eq!(find_app(&all, "krita"), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_script_tells_how_it_ended() {
        assert!(script("/usr/bin/true", &[]).is_ok());
        assert!(script("/usr/bin/false", &[])
            .unwrap_err()
            .contains("mistake"));
    }
}

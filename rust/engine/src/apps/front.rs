//! Detects the currently focused application across Linux (X11/Hyprland/Sway/KDE),
//! macOS, and Windows (C4). Returns `None` cleanly on GNOME Wayland or headless machines.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontApp {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub title: String,
}

/// The program in front. A call in a browser tab counts as the call.
pub fn current_front_app() -> Option<FrontApp> {
    front().map(call_in_a_tab)
}

fn call_in_a_tab(f: FrontApp) -> FrontApp {
    let t = &f.title;
    let meet = t.starts_with("Meet - ") || t.starts_with("Meet – ") || t.starts_with("Google Meet");
    if !meet {
        return f;
    }
    FrontApp {
        id: "meet".to_owned(),
        name: "Google Meet".to_owned(),
        title: f.title,
    }
}

/// Asks the system for the window that is used.
fn front() -> Option<FrontApp> {
    #[cfg(target_os = "linux")]
    {
        linux_front_app()
    }
    #[cfg(target_os = "macos")]
    {
        macos_front_app()
    }
    #[cfg(target_os = "windows")]
    {
        windows_front_app()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

#[cfg(target_os = "linux")]
fn linux_front_app() -> Option<FrontApp> {
    use std::process::Command;

    // 1. Hyprland socket via hyprctl
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        if let Ok(out) = Command::new("hyprctl")
            .args(["activewindow", "-j"])
            .output()
        {
            if out.status.success() {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    let class = v.get("class").and_then(|s| s.as_str()).unwrap_or("");
                    let title = v.get("title").and_then(|s| s.as_str()).unwrap_or("");
                    if !class.is_empty() {
                        return Some(FrontApp {
                            id: class.to_lowercase(),
                            name: class.to_owned(),
                            title: title.to_owned(),
                        });
                    }
                }
            }
        }
    }

    // 2. Sway IPC via swaymsg
    if std::env::var_os("SWAYSOCK").is_some() {
        if let Ok(out) = Command::new("swaymsg").args(["-t", "get_tree"]).output() {
            if out.status.success() {
                if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                    if let Some(app) = find_sway_focused(&v) {
                        return Some(app);
                    }
                }
            }
        }
    }

    // 3. GNOME on Wayland does not expose front app without extensions; return None cleanly.
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();
    let session = std::env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_lowercase();
    if session == "wayland" && desktop.contains("gnome") {
        return None;
    }

    // 4. X11 fallback via xprop / xdotool when DISPLAY is set.
    if std::env::var_os("DISPLAY").is_some() {
        if let Ok(out) = Command::new("xdotool")
            .args(["getactivewindow", "getwindowclassname"])
            .output()
        {
            if out.status.success() {
                let cls = String::from_utf8_lossy(&out.stdout).trim().to_owned();
                if !cls.is_empty() {
                    let title = Command::new("xdotool")
                        .args(["getactivewindow", "getwindowname"])
                        .output()
                        .ok()
                        .filter(|o| o.status.success())
                        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                        .unwrap_or_default();
                    return Some(FrontApp {
                        id: cls.to_lowercase(),
                        name: cls,
                        title,
                    });
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn find_sway_focused(node: &serde_json::Value) -> Option<FrontApp> {
    if node.get("focused").and_then(|b| b.as_bool()) == Some(true) {
        let app_id = node
            .get("app_id")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                node.get("window_properties")
                    .and_then(|wp| wp.get("class"))
                    .and_then(|s| s.as_str())
            });
        if let Some(id) = app_id {
            let title = node.get("name").and_then(|s| s.as_str()).unwrap_or("");
            return Some(FrontApp {
                id: id.to_lowercase(),
                name: id.to_owned(),
                title: title.to_owned(),
            });
        }
    }
    for key in ["nodes", "floating_nodes"] {
        if let Some(arr) = node.get(key).and_then(|v| v.as_array()) {
            for child in arr {
                if let Some(found) = find_sway_focused(child) {
                    return Some(found);
                }
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn macos_front_app() -> Option<FrontApp> {
    use std::process::Command;
    let out = Command::new("osascript")
        .args([
            "-e",
            "tell application \"System Events\" to get {bundle identifier, name} of first process whose frontmost is true",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    let mut parts = raw.splitn(2, ", ");
    let id = parts.next()?.trim().to_lowercase();
    let name = parts.next().unwrap_or(&id).trim().to_owned();
    if id.is_empty() {
        return None;
    }
    Some(FrontApp {
        id,
        name,
        title: String::new(),
    })
}

#[cfg(target_os = "windows")]
fn windows_front_app() -> Option<FrontApp> {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    // SAFETY: the window may close at any time, then the calls fail and give nothing. Each buffer
    // is handed over with its size, and the process is closed again.
    let (title, path) = unsafe {
        let win = GetForegroundWindow();
        if win.is_invalid() {
            return None;
        }
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(win, &mut buf).max(0) as usize;
        let title = String::from_utf16_lossy(&buf[..n]);
        let mut pid = 0;
        GetWindowThreadProcessId(win, Some(&mut pid));
        let mut path = String::new();
        if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut n = buf.len() as u32;
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n)
                .is_ok()
            {
                path = String::from_utf16_lossy(&buf[..n as usize]);
            }
            let _ = CloseHandle(p);
        }
        (title, path)
    };
    let id = path.rsplit('\\').next().unwrap_or_default().to_lowercase();
    let name = title
        .rsplit(" - ")
        .next()
        .unwrap_or(&title)
        .trim()
        .to_owned();
    if id.is_empty() && name.is_empty() {
        return None;
    }
    Some(FrontApp {
        name: if name.is_empty() {
            id.trim_end_matches(".exe").to_owned()
        } else {
            name
        },
        id,
        title,
    })
}

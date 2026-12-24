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

    // 4. X11, and X programs under Wayland.
    static X: std::sync::Mutex<Option<x::Desk>> = std::sync::Mutex::new(None);
    std::env::var_os("DISPLAY")?;
    let mut g = X.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = x::Desk::open();
    }
    match g.as_ref()?.front() {
        Ok(f) => f,
        Err(e) => {
            // The desktop may have started again.
            log::debug!("program in front: {e}");
            *g = None;
            None
        }
    }
}

#[cfg(target_os = "linux")]
mod x {
    use x11rb::connection::Connection;
    use x11rb::errors::ReplyError;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, Window};
    use x11rb::rust_connection::RustConnection;

    use super::FrontApp;

    pub struct Desk {
        c: RustConnection,
        root: Window,
        active: u32,
        name: u32,
    }

    impl Desk {
        pub fn open() -> Option<Self> {
            let (c, n) = x11rb::connect(None).ok()?;
            let root = c.setup().roots.get(n)?.root;
            let atom = |s: &[u8]| Some(c.intern_atom(false, s).ok()?.reply().ok()?.atom);
            let (active, name) = (atom(b"_NET_ACTIVE_WINDOW")?, atom(b"_NET_WM_NAME")?);
            Some(Self {
                c,
                root,
                active,
                name,
            })
        }

        fn bytes(&self, w: Window, what: u32) -> Result<Vec<u8>, ReplyError> {
            let r = self
                .c
                .get_property(false, w, what, AtomEnum::ANY, 0, 1_024)?;
            // The window may be gone by now, which is no trouble of the connection.
            match r.reply() {
                Ok(r) => Ok(r.value),
                Err(ReplyError::X11Error(_)) => Ok(Vec::new()),
                Err(e) => Err(e),
            }
        }

        pub fn front(&self) -> Result<Option<FrontApp>, ReplyError> {
            let r = self
                .c
                .get_property(false, self.root, self.active, AtomEnum::WINDOW, 0, 1)?
                .reply()?;
            let w = r.value32().and_then(|mut v| v.next()).unwrap_or(0);
            if w == 0 {
                return Ok(None);
            }
            // Two names with a zero behind each: of the window, and of the program.
            let class = self.bytes(w, AtomEnum::WM_CLASS.into())?;
            let all: Vec<&[u8]> = class.split(|b| *b == 0).filter(|p| !p.is_empty()).collect();
            let Some(name) = all.last().map(|n| String::from_utf8_lossy(n).into_owned()) else {
                return Ok(None);
            };
            let mut title = self.bytes(w, self.name)?;
            if title.is_empty() {
                title = self.bytes(w, AtomEnum::WM_NAME.into())?;
            }
            Ok(Some(FrontApp {
                id: name.to_lowercase(),
                name,
                title: String::from_utf8_lossy(&title).trim().to_owned(),
            }))
        }
    }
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
    use crate::media::screen::macos::{app_part, attribute};
    let app = objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let text = |s: Option<objc2::rc::Retained<objc2_foundation::NSString>>| {
        s.map(|s| s.to_string()).unwrap_or_default()
    };
    let (id, name) = (text(app.bundleIdentifier()), text(app.localizedName()));
    if id.is_empty() && name.is_empty() {
        return None;
    }
    // Only told when yfph may control the Mac.
    let title = app_part(app.processIdentifier())
        .and_then(|a| attribute(&a, "AXFocusedWindow"))
        .and_then(|w| attribute(&w, "AXTitle"))
        .and_then(|t| t.downcast::<objc2_foundation::NSString>().ok());
    Some(FrontApp {
        id: id.to_lowercase(),
        name,
        title: text(title),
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

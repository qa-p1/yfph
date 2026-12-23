//! Window placement step (`window {place}`) for Deck macros (C5).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowPlace {
    Left,
    Right,
    Max,
    Min,
    Center,
    NextScreen,
}

impl WindowPlace {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "max" | "maximize" | "maximized" | "full" => Some(Self::Max),
            "min" | "minimize" | "minimized" => Some(Self::Min),
            "center" | "centre" => Some(Self::Center),
            "next" | "next_screen" | "nextscreen" | "monitor" => Some(Self::NextScreen),
            _ => None,
        }
    }
}

/// Applies a window placement command to the currently focused window.
pub fn place_front_window(place: WindowPlace) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows_place(place)
    }
    #[cfg(target_os = "macos")]
    {
        macos_place(place)
    }
    #[cfg(target_os = "linux")]
    {
        linux_place(place)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = place;
        Err("Window placement is not supported on this platform.".to_owned())
    }
}

#[cfg(target_os = "windows")]
fn windows_place(place: WindowPlace) -> Result<(), String> {
    use std::ffi::c_void;

    const SW_MAXIMIZE: i32 = 3;
    const SW_MINIMIZE: i32 = 6;
    const SW_RESTORE: i32 = 9;
    const MONITOR_DEFAULTTONEAREST: u32 = 2;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfo {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, cmd: i32) -> i32;
        fn MonitorFromWindow(hwnd: *mut c_void, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(hmon: *mut c_void, lpmi: *mut MonitorInfo) -> i32;
        fn MoveWindow(
            hwnd: *mut c_void,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            repaint: i32,
        ) -> i32;
    }

    // SAFETY: Win32 window/monitor handles are checked for null before dereference and structs are zero-initialized with valid `cb_size`.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return Err("No active window found.".to_owned());
        }
        match place {
            WindowPlace::Max => {
                ShowWindow(hwnd, SW_MAXIMIZE);
                return Ok(());
            }
            WindowPlace::Min => {
                ShowWindow(hwnd, SW_MINIMIZE);
                return Ok(());
            }
            _ => {}
        }
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MonitorInfo {
            cb_size: std::mem::size_of::<MonitorInfo>() as u32,
            rc_monitor: Rect::default(),
            rc_work: Rect::default(),
            dw_flags: 0,
        };
        if hmon.is_null() || GetMonitorInfoW(hmon, &mut info) == 0 {
            return Err("Could not read display bounds.".to_owned());
        }
        ShowWindow(hwnd, SW_RESTORE);
        let work = info.rc_work;
        let w = (work.right - work.left).max(200);
        let h = (work.bottom - work.top).max(200);
        let (x, y, nw, nh) = match place {
            WindowPlace::Left => (work.left, work.top, w / 2, h),
            WindowPlace::Right => (work.left + w / 2, work.top, w / 2, h),
            WindowPlace::Center => (
                work.left + w / 8,
                work.top + h / 8,
                (w * 3) / 4,
                (h * 3) / 4,
            ),
            WindowPlace::NextScreen => (work.left + w, work.top, w, h),
            WindowPlace::Max | WindowPlace::Min => unreachable!(),
        };
        MoveWindow(hwnd, x, y, nw, nh, 1);
        Ok(())
    }
}

#[cfg(target_os = "macos")]
fn macos_place(place: WindowPlace) -> Result<(), String> {
    use std::process::Command;

    let script = match place {
        WindowPlace::Left => {
            "tell application \"Finder\" to set b to bounds of window of desktop\n\
             set w to item 3 of b\nset h to item 4 of b\n\
             tell application \"System Events\" to tell first process whose frontmost is true\n\
             set position of window 1 to {0, 25}\nset size of window 1 to {w / 2, h - 25}\nend tell"
        }
        WindowPlace::Right => {
            "tell application \"Finder\" to set b to bounds of window of desktop\n\
             set w to item 3 of b\nset h to item 4 of b\n\
             tell application \"System Events\" to tell first process whose frontmost is true\n\
             set position of window 1 to {w / 2, 25}\nset size of window 1 to {w / 2, h - 25}\nend tell"
        }
        WindowPlace::Max => {
            "tell application \"Finder\" to set b to bounds of window of desktop\n\
             set w to item 3 of b\nset h to item 4 of b\n\
             tell application \"System Events\" to tell first process whose frontmost is true\n\
             set position of window 1 to {0, 25}\nset size of window 1 to {w, h - 25}\nend tell"
        }
        WindowPlace::Min => {
            "tell application \"System Events\" to tell first process whose frontmost is true\n\
             set value of attribute \"AXMinimized\" of window 1 to true\nend tell"
        }
        WindowPlace::Center | WindowPlace::NextScreen => {
            "tell application \"Finder\" to set b to bounds of window of desktop\n\
             set w to item 3 of b\nset h to item 4 of b\n\
             tell application \"System Events\" to tell first process whose frontmost is true\n\
             set position of window 1 to {w / 8, h / 8}\nset size of window 1 to {w * 3 / 4, h * 3 / 4}\nend tell"
        }
    };
    let status = Command::new("osascript")
        .args(["-e", script])
        .status()
        .map_err(|e| format!("Could not move window: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("Accessibility permission is needed to move windows.".to_owned())
    }
}

#[cfg(target_os = "linux")]
fn linux_place(place: WindowPlace) -> Result<(), String> {
    use std::process::Command;

    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        let arg = match place {
            WindowPlace::Max => "fullscreen,1",
            WindowPlace::Left => "movewindow,l",
            WindowPlace::Right => "movewindow,r",
            WindowPlace::Center => "centerwindow",
            WindowPlace::Min => "movetoworkspacesilent,special",
            WindowPlace::NextScreen => "movecurrentworkspacetomonitor,+1",
        };
        let status = Command::new("hyprctl")
            .args(["dispatch", arg])
            .status()
            .map_err(|e| format!("hyprctl failed: {e}"))?;
        return if status.success() {
            Ok(())
        } else {
            Err("Could not move Hyprland window.".to_owned())
        };
    }

    if std::env::var_os("SWAYSOCK").is_some() {
        let cmd = match place {
            WindowPlace::Max => "fullscreen toggle",
            WindowPlace::Left => "move left",
            WindowPlace::Right => "move right",
            WindowPlace::Center => "move position center",
            WindowPlace::Min => "move scratchpad",
            WindowPlace::NextScreen => "move container to output right",
        };
        let status = Command::new("swaymsg")
            .arg(cmd)
            .status()
            .map_err(|e| format!("swaymsg failed: {e}"))?;
        return if status.success() {
            Ok(())
        } else {
            Err("Could not move Sway window.".to_owned())
        };
    }

    if std::env::var_os("DISPLAY").is_some() {
        let args: &[&str] = match place {
            WindowPlace::Max => &["-r", ":ACTIVE:", "-b", "add,maximized_vert,maximized_horz"],
            WindowPlace::Min => &["-r", ":ACTIVE:", "-b", "add,hidden"],
            WindowPlace::Left => &["-r", ":ACTIVE:", "-e", "0,0,0,960,1040"],
            WindowPlace::Right => &["-r", ":ACTIVE:", "-e", "0,960,0,960,1040"],
            WindowPlace::Center => &["-r", ":ACTIVE:", "-e", "0,240,120,1440,810"],
            WindowPlace::NextScreen => &["-r", ":ACTIVE:", "-e", "0,1920,0,1920,1040"],
        };
        let status = Command::new("wmctrl")
            .args(args)
            .status()
            .map_err(|_| "Install wmctrl to move windows on X11.".to_owned())?;
        return if status.success() {
            Ok(())
        } else {
            Err("Could not place the active window.".to_owned())
        };
    }

    Err("Window placement is not available in this desktop session.".to_owned())
}

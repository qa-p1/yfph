//! Whether nobody is at the computer: it is locked, or its screens are off.

pub fn resting() -> bool {
    imp::resting()
}

#[cfg(target_os = "windows")]
mod imp {
    use windows::Win32::System::StationsAndDesktops::{
        CloseDesktop, OpenInputDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS,
    };

    pub fn resting() -> bool {
        // SAFETY: the handle is closed at once. The desktop of the lock screen refuses to open.
        unsafe {
            match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
                Ok(d) => {
                    let _ = CloseDesktop(d);
                    false
                }
                Err(_) => true,
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSDictionary, NSNumber, NSString};

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGSessionCopyCurrentDictionary() -> *mut NSDictionary<NSString, AnyObject>;
        fn CGDisplayIsAsleep(display: u32) -> u32;
        fn CGMainDisplayID() -> u32;
    }

    pub fn resting() -> bool {
        // SAFETY: a "copy" call gives an object that is ours; it can be missing.
        let session = unsafe { Retained::from_raw(CGSessionCopyCurrentDictionary()) };
        let locked = session
            .and_then(|s| s.objectForKey(&NSString::from_str("CGSSessionScreenIsLocked")))
            .and_then(|v| v.downcast::<NSNumber>().ok())
            .is_some_and(|n| n.as_bool());
        // SAFETY: only questions about a display.
        locked || unsafe { CGDisplayIsAsleep(CGMainDisplayID()) } != 0
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use zbus::blocking::Connection;

    fn hint(name: &str, path: &str, from: &str, what: &str) -> Option<bool> {
        let c = Connection::system().ok()?;
        let r = c
            .call_method(
                Some(name),
                path,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(from, what),
            )
            .ok()?;
        let v: zbus::zvariant::OwnedValue = r.body().deserialize().ok()?;
        bool::try_from(v).ok()
    }

    pub fn resting() -> bool {
        let login = "org.freedesktop.login1";
        hint(
            login,
            "/org/freedesktop/login1/session/auto",
            "org.freedesktop.login1.Session",
            "LockedHint",
        )
        .unwrap_or(false)
    }
}

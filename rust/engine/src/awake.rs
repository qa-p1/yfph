//! While something streams, the computer does not fall asleep by itself, and its timers are exact.
//!
//! To save power, macOS and Windows let the timers of programs without a window come late, a Mac by a tenth of a
//! second. Pictures and sound need them on time. And a computer that sleeps would not hear the baby.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

struct Holders {
    n: usize,
    /// A thread has the computer awake.
    running: bool,
}

static HOLDERS: Mutex<Holders> = Mutex::new(Holders {
    n: 0,
    running: false,
});
static CHANGED: Condvar = Condvar::new();

/// A stream that comes back at once should not switch everything off and on.
const LINGER: Duration = Duration::from_secs(3);

/// Lasts until it is dropped. Any number may be held.
pub struct Awake(());

fn lock() -> MutexGuard<'static, Holders> {
    HOLDERS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Awake {
    pub fn hold() -> Self {
        let mut g = lock();
        g.n += 1;
        if !g.running {
            // The systems may take a moment to answer, and nobody should wait for that.
            let begun = std::thread::Builder::new()
                .name("yfph-awake".to_owned())
                .spawn(keep);
            g.running = begun.is_ok();
        }
        CHANGED.notify_all();
        Self(())
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        lock().n -= 1;
        CHANGED.notify_all();
    }
}

fn keep() {
    let _held = system::hold();
    let mut g = lock();
    loop {
        g = CHANGED
            .wait_while(g, |h| h.n > 0)
            .unwrap_or_else(PoisonError::into_inner);
        g = CHANGED
            .wait_timeout_while(g, LINGER, |h| h.n == 0)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
        if g.n == 0 {
            g.running = false;
            return;
        }
    }
}

const WHY: &str = "A phone is in use";

#[cfg(target_os = "macos")]
mod system {
    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};

    pub struct Held(Retained<ProtocolObject<dyn NSObjectProtocol>>);

    pub fn hold() -> Held {
        let how = NSActivityOptions::UserInitiated | NSActivityOptions::LatencyCritical;
        let why = NSString::from_str(super::WHY);
        Held(NSProcessInfo::processInfo().beginActivityWithOptions_reason(how, &why))
    }

    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: it is what `beginActivityWithOptions_reason` gave.
            unsafe { NSProcessInfo::processInfo().endActivity(&self.0) };
        }
    }
}

#[cfg(target_os = "windows")]
mod system {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
    use windows::Win32::System::Power::{
        PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, ProcessPowerThrottling, SetProcessInformation,
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
        REASON_CONTEXT, REASON_CONTEXT_0,
    };

    pub struct Held(Option<HANDLE>);

    /// With `ours` false the system decides again. An older Windows does not know the second one.
    fn throttle(ours: bool) {
        for what in [
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        ] {
            let state = PROCESS_POWER_THROTTLING_STATE {
                Version: 1,
                ControlMask: if ours { what } else { 0 },
                StateMask: 0,
            };
            // SAFETY: the pointer and the size are those of `state`, which outlives the call.
            let _ = unsafe {
                SetProcessInformation(
                    GetCurrentProcess(),
                    ProcessPowerThrottling,
                    std::ptr::from_ref(&state).cast(),
                    size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
                )
            };
        }
    }

    pub fn hold() -> Held {
        throttle(true);
        let mut why: Vec<u16> = super::WHY.encode_utf16().chain([0]).collect();
        let context = REASON_CONTEXT {
            Version: 0,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(why.as_mut_ptr()),
            },
        };
        // SAFETY: `timeEndPeriod` follows in `drop`. The text outlives the call, which copies it.
        let asked = unsafe {
            timeBeginPeriod(1);
            PowerCreateRequest(&context)
                .inspect(|h| {
                    if let Err(e) = PowerSetRequest(*h, PowerRequestSystemRequired) {
                        log::debug!("not kept awake: {e}");
                    }
                })
                .ok()
        };
        Held(asked)
    }

    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once, and `timeBeginPeriod` was called before.
            unsafe {
                if let Some(h) = self.0.take() {
                    let _ = PowerClearRequest(h, PowerRequestSystemRequired);
                    let _ = CloseHandle(h);
                }
                timeEndPeriod(1);
            }
            throttle(false);
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;

    use zbus::blocking::Connection;
    use zbus::zvariant::{OwnedFd, OwnedObjectPath, Value};

    /// Both end when they are dropped: the desktop's with its connection, the system's with its file.
    pub struct Held(
        #[allow(dead_code)] Option<Connection>,
        #[allow(dead_code)] Option<OwnedFd>,
    );

    /// GNOME and KDE listen to the portal, others to systemd.
    pub fn hold() -> Held {
        Held(
            desktop()
                .map_err(|e| log::debug!("the desktop may sleep: {e}"))
                .ok(),
            login()
                .map_err(|e| log::debug!("the system may sleep: {e}"))
                .ok(),
        )
    }

    fn desktop() -> zbus::Result<Connection> {
        const SUSPEND: u32 = 4;
        let c = Connection::session()?;
        let more = HashMap::from([("reason", Value::from(super::WHY))]);
        c.call_method(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.portal.Inhibit"),
            "Inhibit",
            &("", SUSPEND, more),
        )?
        .body()
        .deserialize::<OwnedObjectPath>()?;
        Ok(c)
    }

    fn login() -> zbus::Result<OwnedFd> {
        Connection::system()?
            .call_method(
                Some("org.freedesktop.login1"),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                "Inhibit",
                &("idle", "yfph", super::WHY, "block"),
            )?
            .body()
            .deserialize()
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod system {
    pub fn hold() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_ends_a_moment_after_the_last_one() {
        let a = Awake::hold();
        let b = Awake::hold();
        assert!(lock().running);
        drop(a);
        std::thread::sleep(LINGER + Duration::from_millis(300));
        assert!(lock().running, "one is still there");
        drop(b);
        let end = std::time::Instant::now() + Duration::from_secs(60);
        // Other tests of this program may hold it too.
        while lock().n == 0 && lock().running {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(Duration::from_millis(50));
        }
        let again = Awake::hold();
        assert!(lock().running);
        drop(again);
    }
}

//! Power control, 10-second cancel window, Wake-on-LAN, walk-away lock, and Linux-only unlock (K3).

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerAction {
    Lock,
    Sleep,
    Restart,
    ShutDown,
}

impl PowerAction {
    /// Restart and ShutDown always allow a 10-second cancel window before executing.
    pub fn default_delay(self) -> Duration {
        match self {
            Self::Restart | Self::ShutDown => Duration::from_secs(10),
            Self::Lock | Self::Sleep => Duration::ZERO,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPower {
    pub action: PowerAction,
    pub execute_at: Instant,
}

/// Schedules power actions with a cancellable 10-second countdown for Restart and Shut down.
#[derive(Default)]
pub struct PowerScheduler {
    pending: Option<PendingPower>,
}

impl PowerScheduler {
    pub fn new() -> Self {
        Self { pending: None }
    }

    pub fn schedule(
        &mut self,
        action: PowerAction,
        in_seconds: Option<u64>,
        now: Instant,
    ) -> PendingPower {
        let delay = match in_seconds {
            Some(s) => Duration::from_secs(s),
            None => action.default_delay(),
        };
        let p = PendingPower {
            action,
            execute_at: now + delay,
        };
        self.pending = Some(p.clone());
        p
    }

    pub fn cancel(&mut self) -> bool {
        self.pending.take().is_some()
    }

    pub fn pending(&self) -> Option<&PendingPower> {
        self.pending.as_ref()
    }

    /// Fires and clears the pending action once `now >= execute_at`.
    pub fn poll_due(&mut self, now: Instant) -> Option<PowerAction> {
        if let Some(p) = &self.pending {
            if now >= p.execute_at {
                let act = p.action;
                self.pending = None;
                return Some(act);
            }
        }
        None
    }
}

/// Builds the exact 102-byte IEEE Wake-on-LAN magic packet (`6 × 0xFF` followed by `16 × MAC`).
pub fn build_wol_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut pkt = [0u8; 102];
    pkt[0..6].fill(0xFF);
    for i in 0..16 {
        let off = 6 + i * 6;
        pkt[off..off + 6].copy_from_slice(&mac);
    }
    pkt
}

/// Parses a `AA:BB:CC:DD:EE:FF` or `AA-BB-CC-DD-EE-FF` MAC address.
pub fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let parts: Vec<&str> = text.split([':', '-']).collect();
    if parts.len() != 6 {
        return None;
    }
    let mut mac = [0u8; 6];
    for (i, p) in parts.iter().enumerate() {
        mac[i] = u8::from_str_radix(p, 16).ok()?;
    }
    Some(mac)
}

/// Broadcasts a 102-byte Wake-on-LAN magic packet over UDP port 9.
pub fn send_wol(mac: [u8; 6]) -> Result<(), std::io::Error> {
    let pkt = build_wol_packet(mac);
    let sock = UdpSocket::bind("0.0.0.0:0")?;
    sock.set_broadcast(true)?;
    sock.send_to(&pkt, "255.255.255.255:9")?;
    Ok(())
}

/// Monitors Bluetooth signal strength (RSSI in dBm) and triggers lock when weak/absent for 20 s.
pub struct WalkAwayGuard {
    weak_threshold_dbm: i16,
    hold_duration: Duration,
    weak_since: Option<Instant>,
    locked_triggered: bool,
}

impl Default for WalkAwayGuard {
    fn default() -> Self {
        Self::new(-80, Duration::from_secs(20))
    }
}

impl WalkAwayGuard {
    pub fn new(weak_threshold_dbm: i16, hold_duration: Duration) -> Self {
        Self {
            weak_threshold_dbm,
            hold_duration,
            weak_since: None,
            locked_triggered: false,
        }
    }

    /// Feeds latest optional RSSI (`None` means device out of Bluetooth range).
    /// Returns `true` once when the PC should be locked.
    pub fn feed(&mut self, rssi_dbm: Option<i16>, now: Instant) -> bool {
        let is_weak = match rssi_dbm {
            None => true,
            Some(v) => v <= self.weak_threshold_dbm,
        };
        if !is_weak {
            self.weak_since = None;
            self.locked_triggered = false;
            return false;
        }
        let start = *self.weak_since.get_or_insert(now);
        if !self.locked_triggered && now.duration_since(start) >= self.hold_duration {
            self.locked_triggered = true;
            return true;
        }
        false
    }
}

/// Returns whether safe passwordless unlock (`loginctl unlock-session`) is supported on this OS.
/// Never stores the computer's password; hidden on Windows and macOS.
pub fn safe_unlock_supported() -> bool {
    cfg!(target_os = "linux")
}

/// Executes OS-level safe unlock (Linux `loginctl unlock-session` only).
pub fn try_safe_unlock() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let status = std::process::Command::new("loginctl")
            .arg("unlock-session")
            .status()
            .map_err(|e| format!("Could not run loginctl: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("loginctl unlock-session refused to unlock the current session.".to_string())
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        Err("Unlock from the phone is only available on Linux.".to_string())
    }
}

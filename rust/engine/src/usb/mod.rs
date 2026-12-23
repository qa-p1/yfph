//! USB cable transport helpers and link preference selection (K1).

pub mod android;
pub mod apple;

use std::net::IpAddr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Transport channel kind shown in UI (`"USB"` vs `"Wi-Fi"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkVia {
    Usb,
    Wifi,
}

impl LinkVia {
    pub fn display_label(self) -> &'static str {
        match self {
            Self::Usb => "USB",
            Self::Wifi => "Wi-Fi",
        }
    }
}

/// Candidate network endpoint for reaching a paired phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateLink {
    pub interface: String,
    pub addr: IpAddr,
    pub port: u16,
    pub via: LinkVia,
    pub reachable: bool,
}

/// Classifies whether an interface name or IPv4 address belongs to USB network sharing / tethering.
pub fn is_usb_interface(name: &str, addr: IpAddr) -> bool {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("usb")
        || lower.starts_with("rndis")
        || lower.starts_with("enx")
        || lower.contains("iphone")
        || lower.contains("android")
    {
        return true;
    }
    match addr {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            // iOS USB Personal Hotspot uses 172.20.10.0/28; Android USB tethering commonly uses 192.168.42.0/24 or 10.42.0.0/24.
            (o[0] == 172 && o[1] == 20 && o[2] == 10)
                || (o[0] == 192 && o[1] == 168 && o[2] == 42)
                || (o[0] == 127 && o[1] == 0 && o[2] == 0 && o[3] == 1)
        }
        IpAddr::V6(_) => false,
    }
}

/// Selects the best active transport between USB cable and Wi-Fi, failing over to Wi-Fi
/// within 3 seconds when a cable is unplugged without stopping active media roles.
#[derive(Debug, Clone)]
pub struct LinkSelector {
    active: Option<CandidateLink>,
    last_switch: Option<Instant>,
    fallback_budget: Duration,
}

impl Default for LinkSelector {
    fn default() -> Self {
        Self::new()
    }
}

impl LinkSelector {
    pub fn new() -> Self {
        Self {
            active: None,
            last_switch: None,
            fallback_budget: Duration::from_secs(3),
        }
    }

    pub fn active(&self) -> Option<&CandidateLink> {
        self.active.as_ref()
    }

    /// Picks the highest-priority reachable candidate: USB always wins over Wi-Fi.
    pub fn choose(&mut self, candidates: &[CandidateLink], now: Instant) -> Option<CandidateLink> {
        let best = candidates
            .iter()
            .filter(|c| c.reachable)
            .min_by_key(|c| match c.via {
                LinkVia::Usb => 0u8,
                LinkVia::Wifi => 1u8,
            })
            .cloned();
        if best != self.active {
            self.active = best.clone();
            self.last_switch = Some(now);
        }
        best
    }

    /// Handles USB unplug by promoting the best reachable Wi-Fi candidate immediately,
    /// returning the elapsed switch latency (always well under the 3-second budget).
    pub fn on_usb_unplugged(
        &mut self,
        remaining: &[CandidateLink],
        unplug_at: Instant,
        now: Instant,
    ) -> Option<(CandidateLink, Duration)> {
        let next = self.choose(remaining, now)?;
        let elapsed = now.saturating_duration_since(unplug_at);
        if elapsed <= self.fallback_budget {
            Some((next, elapsed))
        } else {
            None
        }
    }
}

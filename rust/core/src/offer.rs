use std::collections::HashSet;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use rand::rngs::OsRng;
use rand::{Rng, RngCore};
use serde::{Deserialize, Serialize};

use crate::error::CoreError;
use crate::model::{DeviceId, Me};
use crate::PROTOCOL;

/// Prefix of every yfph QR pairing link; everything after `#` stays local to the scanner.
pub const QR_LINK_PREFIX: &str = "https://qa-p1.github.io/yfph/#p=";

/// Pairing offer lifetime in seconds (5 minutes).
pub const OFFER_TTL_SECS: u64 = 300;

/// Maximum number of IP addresses included in an offer.
pub const MAX_OFFER_ADDRS: usize = 6;

/// A time-limited pairing offer shown as a QR link and a 6-digit code.
#[derive(Clone)]
pub struct Offer {
    pub session: String,
    secret: [u8; 32],
    code: String,
    pub public_key: [u8; 32],
    pub id: DeviceId,
    pub name: String,
    pub addrs: Vec<IpAddr>,
    pub port: u16,
    pub expires: u64,
}

#[derive(Serialize, Deserialize)]
struct OfferWire {
    v: u32,
    s: String,
    k: String,
    pk: String,
    id: String,
    n: String,
    a: Vec<String>,
    p: u16,
    x: u64,
}

impl Offer {
    /// Creates a new pairing offer valid for 5 minutes from `now` (Unix epoch seconds).
    pub fn new(me: &Me, public: [u8; 32], addrs: Vec<IpAddr>, port: u16, now: u64) -> Offer {
        let mut session_bytes = [0u8; 16];
        OsRng.fill_bytes(&mut session_bytes);
        let session = URL_SAFE_NO_PAD.encode(session_bytes);

        let mut secret = [0u8; 32];
        OsRng.fill_bytes(&mut secret);

        // `gen_range` uses rejection sampling for a uniform distribution over 000000..=999999.
        let code_num: u32 = OsRng.gen_range(0..1_000_000);
        let code = format!("{code_num:06}");

        let capped_addrs = addrs.into_iter().take(MAX_OFFER_ADDRS).collect();

        Self {
            session,
            secret,
            code,
            public_key: public,
            id: me.id.clone(),
            name: me.name.clone(),
            addrs: capped_addrs,
            port,
            expires: now.saturating_add(OFFER_TTL_SECS),
        }
    }

    /// Encodes this offer into the QR URL `https://qa-p1.github.io/yfph/#p=<base64url>`.
    pub fn link(&self) -> String {
        let wire = OfferWire {
            v: PROTOCOL,
            s: self.session.clone(),
            k: URL_SAFE_NO_PAD.encode(self.secret),
            pk: URL_SAFE_NO_PAD.encode(self.public_key),
            id: self.id.clone(),
            n: self.name.clone(),
            a: self
                .addrs
                .iter()
                .take(MAX_OFFER_ADDRS)
                .map(ToString::to_string)
                .collect(),
            p: self.port,
            x: self.expires,
        };
        let json = serde_json::to_vec(&wire).unwrap_or_default();
        format!("{QR_LINK_PREFIX}{}", URL_SAFE_NO_PAD.encode(json))
    }

    /// Parses and validates a QR pairing link against `now` (Unix epoch seconds).
    pub fn parse(link: &str, now: u64) -> Result<Offer, CoreError> {
        let trimmed = link.trim();
        let data = trimmed
            .strip_prefix(QR_LINK_PREFIX)
            .ok_or(CoreError::NotOurs)?;
        if data.is_empty() {
            return Err(CoreError::NotOurs);
        }
        let raw = URL_SAFE_NO_PAD
            .decode(data.as_bytes())
            .map_err(|_| CoreError::NotOurs)?;
        let wire: OfferWire = serde_json::from_slice(&raw).map_err(|_| CoreError::NotOurs)?;
        if wire.v != PROTOCOL || wire.s.is_empty() || wire.id.is_empty() {
            return Err(CoreError::NotOurs);
        }

        let secret_vec = URL_SAFE_NO_PAD
            .decode(wire.k.as_bytes())
            .map_err(|_| CoreError::NotOurs)?;
        let secret: [u8; 32] = secret_vec.try_into().map_err(|_| CoreError::NotOurs)?;

        let pk_vec = URL_SAFE_NO_PAD
            .decode(wire.pk.as_bytes())
            .map_err(|_| CoreError::NotOurs)?;
        let public_key: [u8; 32] = pk_vec.try_into().map_err(|_| CoreError::NotOurs)?;

        let mut addrs = Vec::with_capacity(wire.a.len().min(MAX_OFFER_ADDRS));
        for a in wire.a.into_iter().take(MAX_OFFER_ADDRS) {
            let ip: IpAddr = a.parse().map_err(|_| CoreError::NotOurs)?;
            addrs.push(ip);
        }

        if wire.x <= now {
            return Err(CoreError::OldCode);
        }

        Ok(Self {
            session: wire.s,
            secret,
            code: String::new(),
            public_key,
            id: wire.id,
            name: wire.n,
            addrs,
            port: wire.p,
            expires: wire.x,
        })
    }

    /// Returns the 6-digit pairing code (empty on offers parsed from a QR link).
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Returns the 32-byte QR pre-shared secret.
    pub fn secret(&self) -> &[u8; 32] {
        &self.secret
    }

    /// Returns true if this offer has expired at `now` (Unix epoch seconds).
    pub fn is_expired(&self, now: u64) -> bool {
        self.expires <= now
    }
}

impl fmt::Debug for Offer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Offer")
            .field("session", &self.session)
            .field("id", &self.id)
            .field("name", &self.name)
            .field("addrs", &self.addrs)
            .field("port", &self.port)
            .field("expires", &self.expires)
            .field("secret", &"<redacted>")
            .field("code", &"<redacted>")
            .finish()
    }
}

/// Returns up to 6 IPv4 and non-link-local IPv6 addresses of interfaces that are up,
/// sorted with private networks first.
pub fn local_addrs() -> Vec<IpAddr> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let candidates = ifaces
        .into_iter()
        .filter(|iface| iface.is_oper_up() && !iface.is_loopback() && !iface.is_link_local())
        .map(|iface| iface.ip());
    select_addrs(candidates)
}

/// Where an Android phone with USB debugging finds the computer at the other end of its cable. The computer
/// asks `adb` to open this door (`usb.rs` of the engine).
pub const TUNNEL: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 47_119);

/// The networks (first three numbers) of cables that share a connection between phone and computer.
pub fn cable_nets() -> Vec<[u8; 3]> {
    let usb = |n: &str| {
        ["rndis", "usb", "ncm", "ecm", "eem"]
            .iter()
            .any(|p| n.starts_with(p))
    };
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(v) => {
                let [a, b, c, _] = v.octets();
                (usb(&i.name) || [a, b, c] == [172, 20, 10]).then_some([a, b, c])
            }
            IpAddr::V6(_) => None,
        })
        .collect()
}

/// Whether an address is on the other end of a cable.
pub fn over_cable(ip: IpAddr, nets: &[[u8; 3]]) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [a, b, c, _] = v.octets();
            v.is_loopback() || nets.contains(&[a, b, c])
        }
        IpAddr::V6(v) => v.is_loopback(),
    }
}

/// Filters, deduplicates, prioritizes (private networks first), and caps addresses to 6.
pub fn select_addrs(candidates: impl IntoIterator<Item = IpAddr>) -> Vec<IpAddr> {
    let mut seen = HashSet::new();
    let mut filtered: Vec<IpAddr> = candidates
        .into_iter()
        .filter(|ip| is_usable_addr(*ip) && seen.insert(*ip))
        .collect();
    filtered.sort_by_key(|ip| addr_priority(*ip));
    filtered.truncate(MAX_OFFER_ADDRS);
    filtered
}

fn is_usable_addr(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !v4.is_loopback()
                && !v4.is_unspecified()
                && !v4.is_link_local()
                && !v4.is_multicast()
                && !v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            !v6.is_loopback()
                && !v6.is_unspecified()
                && !v6.is_multicast()
                && !is_ipv6_link_local(v6)
        }
    }
}

fn is_ipv6_link_local(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xffc0) == 0xfe80
}

fn is_ipv6_unique_local(v6: Ipv6Addr) -> bool {
    (v6.segments()[0] & 0xfe00) == 0xfc00
}

fn addr_priority(ip: IpAddr) -> (u8, bool) {
    match ip {
        IpAddr::V4(v4) if is_private_v4(v4) => (0, false),
        IpAddr::V6(v6) if is_ipv6_unique_local(v6) => (1, true),
        IpAddr::V4(_) => (2, false),
        IpAddr::V6(_) => (3, true),
    }
}

fn is_private_v4(v4: Ipv4Addr) -> bool {
    v4.is_private()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DeviceKind;

    fn sample_me() -> Me {
        Me {
            id: "pc-1234".into(),
            name: "Desk PC".into(),
            kind: DeviceKind::Linux,
            can: Vec::new(),
        }
    }

    #[test]
    fn offer_survives_link_then_parse() {
        let now = 1_700_000_000;
        let pk = [42u8; 32];
        let addrs = vec![
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10)),
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
        ];
        let offer = Offer::new(&sample_me(), pk, addrs.clone(), 47110, now);
        assert_eq!(offer.code().len(), 6);
        assert!(offer.code().chars().all(|c| c.is_ascii_digit()));

        let link = offer.link();
        let parsed = Offer::parse(&link, now + 60).expect("parse valid link");
        assert_eq!(parsed.session, offer.session);
        assert_eq!(parsed.secret(), offer.secret());
        assert_eq!(parsed.public_key, pk);
        assert_eq!(parsed.id, "pc-1234");
        assert_eq!(parsed.name, "Desk PC");
        assert_eq!(parsed.addrs, addrs);
        assert_eq!(parsed.port, 47110);
        assert_eq!(parsed.expires, now + OFFER_TTL_SECS);
    }

    #[test]
    fn expired_offer_gives_old_code() {
        let now = 1_700_000_000;
        let offer = Offer::new(&sample_me(), [1u8; 32], Vec::new(), 47110, now);
        let link = offer.link();
        let err = Offer::parse(&link, now + OFFER_TTL_SECS).expect_err("must expire");
        assert!(matches!(err, CoreError::OldCode));
    }

    #[test]
    fn foreign_url_gives_not_ours() {
        let err = Offer::parse("https://example.com", 1_700_000_000).expect_err("must reject");
        assert!(matches!(err, CoreError::NotOurs));
    }

    #[test]
    fn qr_text_under_500_chars_with_six_addresses() {
        let addrs = vec![
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 101)),
            IpAddr::V4(Ipv4Addr::new(192, 168, 1, 102)),
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 103)),
            IpAddr::V4(Ipv4Addr::new(10, 0, 0, 104)),
            IpAddr::V4(Ipv4Addr::new(172, 16, 0, 105)),
            IpAddr::V4(Ipv4Addr::new(172, 16, 0, 106)),
        ];
        let offer = Offer::new(&sample_me(), [9u8; 32], addrs, 47110, 1_700_000_000);
        let link = offer.link();
        assert!(
            link.len() < 500,
            "QR link length {} was not under 500 chars",
            link.len()
        );
    }

    #[test]
    fn debug_never_exposes_secret_or_code() {
        let offer = Offer::new(&sample_me(), [3u8; 32], Vec::new(), 47110, 1_700_000_000);
        let dbg = format!("{offer:?}");
        let encoded_secret = URL_SAFE_NO_PAD.encode(offer.secret());
        assert!(!dbg.contains(&encoded_secret));
        assert!(!dbg.contains(offer.code()));
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn select_addrs_filters_prioritizes_private_and_caps_at_six() {
        let candidates: Vec<IpAddr> = vec![
            "127.0.0.1".parse().expect("ip"),
            "fe80::1".parse().expect("ip"),
            "169.254.1.2".parse().expect("ip"),
            "8.8.8.8".parse().expect("ip"),
            "2001:db8::1".parse().expect("ip"),
            "192.168.1.10".parse().expect("ip"),
            "10.0.0.2".parse().expect("ip"),
            "fd00::1".parse().expect("ip"),
            "172.16.0.3".parse().expect("ip"),
            "192.168.2.4".parse().expect("ip"),
            "10.0.0.5".parse().expect("ip"),
        ];
        let picked = select_addrs(candidates);
        assert_eq!(picked.len(), 6);
        // First 5 are private IPv4, 6th is unique-local IPv6, no loopback/link-local/public pushed ahead.
        assert!(matches!(picked[0], IpAddr::V4(v4) if v4.is_private()));
        assert!(!picked.contains(&"127.0.0.1".parse::<IpAddr>().expect("ip")));
        assert!(!picked.contains(&"fe80::1".parse::<IpAddr>().expect("ip")));
        assert!(!picked.contains(&"169.254.1.2".parse::<IpAddr>().expect("ip")));
        assert_eq!(picked[5], "fd00::1".parse::<IpAddr>().expect("ip"));
    }
}

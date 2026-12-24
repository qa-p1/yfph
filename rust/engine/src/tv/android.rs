//! Android TV and Google TV: the remote service that Google's own phone app uses.

use std::io::{Read, Write};
use std::net::IpAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sha2::{Digest, Sha256};

use super::net::{just_waits, tls, Own, Tls};
use super::proto::{unframe, Msg};
use super::{App, Did, Key, Remote, Trouble, Volume};

const REMOTE: u16 = 6466;
const PAIR: u16 = 6467;
/// What this remote can do: answer pings, keys, typing, power, volume, opening apps.
const FEATURES: u64 = 1 | 2 | 4 | 32 | 64 | 512;

/// Apps with their names in the Play store. The TV does not tell which ones it has.
const APPS: [(&str, &str); 12] = [
    ("com.netflix.ninja", "Netflix"),
    ("com.google.android.youtube.tv", "YouTube"),
    ("com.amazon.amazonvideo.livingroom", "Prime Video"),
    ("com.disney.disneyplus", "Disney+"),
    ("com.apple.atve.androidtv.appletv", "Apple TV"),
    ("com.spotify.tv.android", "Spotify"),
    ("com.google.android.youtube.tvmusic", "YouTube Music"),
    ("tv.twitch.android.app", "Twitch"),
    ("com.plexapp.android", "Plex"),
    ("org.jellyfin.androidtv", "Jellyfin"),
    ("org.xbmc.kodi", "Kodi"),
    ("org.videolan.vlc", "VLC"),
];

/// The key and the certificate by which TVs know this computer.
pub struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
}

impl Identity {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let (c, k) = (dir.join("tv_cert.der"), dir.join("tv_key.der"));
        if let (Ok(cert), Ok(key)) = (std::fs::read(&c), std::fs::read(&k)) {
            if numbers(&cert).is_some() {
                return Ok(Self { cert, key });
            }
        }
        let me = Self::new()?;
        let keep = std::fs::write(&c, &me.cert).and_then(|()| private(&k, &me.key));
        keep.map_err(|e| format!("Not saved: {e}"))?;
        Ok(me)
    }

    pub fn new() -> Result<Self, String> {
        let bad = |e: rcgen::Error| {
            log::warn!("tv key: {e}");
            "This computer could not make a key for TVs.".to_owned()
        };
        // The code on the TV is calculated from RSA numbers, so no other kind of key works.
        let key =
            rcgen::KeyPair::generate_rsa_for(&rcgen::PKCS_RSA_SHA256, rcgen::RsaKeySize::_2048)
                .map_err(bad)?;
        let mut p = rcgen::CertificateParams::new(Vec::new()).map_err(bad)?;
        p.distinguished_name.push(rcgen::DnType::CommonName, "yfph");
        let cert = p.self_signed(&key).map_err(bad)?;
        Ok(Self {
            cert: cert.der().to_vec(),
            key: key.serialize_der(),
        })
    }

    pub fn own(&self) -> Own {
        Own {
            cert: CertificateDer::from(self.cert.clone()),
            key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone())),
        }
    }
}

/// Only the person who owns this computer can read it.
fn private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)?.write_all(data)
}

/// The two numbers of an RSA key in a certificate.
fn numbers(cert: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    use x509_parser::prelude::{FromDer, X509Certificate};
    use x509_parser::public_key::PublicKey;
    let (_, c) = X509Certificate::from_der(cert).ok()?;
    let PublicKey::RSA(k) = c.public_key().parsed().ok()? else {
        return None;
    };
    let bare = |b: &[u8]| b.iter().copied().skip_while(|x| *x == 0).collect();
    Some((bare(k.modulus), bare(k.exponent)))
}

/// What proves that the person sees the TV. `None` when the code was typed wrong.
pub fn answer(own: &[u8], tv: &[u8], code: &str) -> Option<Vec<u8>> {
    let byte = |i: usize| u8::from_str_radix(code.get(i..i + 2)?, 16).ok();
    if code.len() != 6 {
        return None;
    }
    let mut h = Sha256::new();
    for cert in [own, tv] {
        let (n, e) = numbers(cert)?;
        h.update(n);
        h.update(e);
    }
    h.update([byte(2)?, byte(4)?]);
    let got = h.finalize().to_vec();
    (got[0] == byte(0)?).then_some(got)
}

struct Talk {
    wire: Tls,
    buf: Vec<u8>,
}

impl Talk {
    fn open(ip: IpAddr, port: u16, me: &Identity) -> Did<Self> {
        Ok(Self {
            wire: tls(ip, port, Some(me.own()))?,
            buf: Vec::new(),
        })
    }

    fn send(&mut self, m: &Msg) -> Did {
        self.wire.write_all(&m.framed()).map_err(|_| Trouble::Off)?;
        self.wire.flush().map_err(|_| Trouble::Off)
    }

    fn receive(&mut self, wait: Duration) -> Did<Option<Msg>> {
        let until = Instant::now() + wait;
        loop {
            if let Some(m) = unframe(&mut self.buf) {
                return Ok(Some(m));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            let left = left.max(Duration::from_millis(1));
            let _ = self.wire.sock.set_read_timeout(Some(left));
            let mut part = [0u8; 2_048];
            match self.wire.read(&mut part) {
                Ok(0) => return Err(Trouble::Off),
                Ok(n) => self.buf.extend(&part[..n]),
                Err(e) if just_waits(&e) => {}
                Err(_) => return Err(Trouble::Off),
            }
        }
    }
}

enum Stage {
    Ready(Talk),
    /// The code is on the TV.
    Pairing(Talk),
}

pub struct Android {
    ip: IpAddr,
    /// For keys, and for pairing.
    ports: (u16, u16),
    me: Identity,
    stage: Stage,
    state: State,
}

/// What the TV told.
#[derive(Default)]
struct State {
    volume: Option<(u64, u64, bool)>,
    /// Which text field is chosen.
    field: (u64, u64),
    awake: bool,
}

impl State {
    /// Learns from a message and says what must be answered.
    fn hear(&mut self, m: &Msg) -> Option<Msg> {
        if let Some(c) = m.msg(1) {
            let ours = FEATURES & c.number(1);
            let about = Msg::new().n(3, 1).b(4, "1").b(5, "atvremote").b(6, "1.0.0");
            return Some(Msg::new().m(1, Msg::new().n(1, ours).m(2, about)));
        }
        if m.has(2) {
            return Some(Msg::new().m(2, Msg::new().n(1, FEATURES)));
        }
        if let Some(p) = m.msg(8) {
            return Some(Msg::new().m(9, Msg::new().n(1, p.number(1))));
        }
        if let Some(k) = m.msg(20) {
            let of = |f: u32| k.msg(f).map_or(0, |a| a.number(1));
            self.field = (of(1), of(2));
        }
        if let Some(f) = m.msg(22).and_then(|s| s.msg(2)) {
            self.field.1 = f.number(1);
        }
        if let Some(b) = m.msg(21) {
            if self.field.0 == 0 {
                self.field.0 = b.number(1);
            }
            if self.field.1 == 0 {
                self.field.1 = b.number(2);
            }
        }
        if let Some(v) = m.msg(50) {
            self.volume = Some((v.number(7), v.number(6), v.number(8) != 0));
        }
        if let Some(s) = m.msg(40) {
            self.awake = s.number(1) != 0;
        }
        None
    }
}

fn pairing(m: Msg) -> Msg {
    let mut all = Msg::new().n(1, 2).n(2, 200);
    all.0.extend(m.0);
    all
}

impl Android {
    pub fn open(ip: IpAddr, me: Identity, name: &str) -> Did<Self> {
        Self::on(ip, (REMOTE, PAIR), me, name)
    }

    pub fn on(ip: IpAddr, ports: (u16, u16), me: Identity, name: &str) -> Did<Self> {
        let stage = match Self::enter(ip, ports.0, &me) {
            Ok((t, state)) => {
                return Ok(Self {
                    ip,
                    ports,
                    me,
                    stage: Stage::Ready(t),
                    state,
                })
            }
            // It hangs up on computers that it does not know.
            Err(_) if super::net::answers(ip, ports.1) => {
                Stage::Pairing(Self::ask(ip, ports.1, &me, name)?)
            }
            Err(e) => return Err(e),
        };
        Ok(Self {
            ip,
            ports,
            me,
            stage,
            state: State::default(),
        })
    }

    fn enter(ip: IpAddr, port: u16, me: &Identity) -> Did<(Talk, State)> {
        let mut t = Talk::open(ip, port, me)?;
        let mut state = State::default();
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if let Some(m) = t.receive(Duration::from_secs(1))? {
                let started = m.has(40);
                if let Some(a) = state.hear(&m) {
                    t.send(&a)?;
                }
                if started {
                    return Ok((t, state));
                }
            }
        }
        Err(Trouble::Off)
    }

    /// Asks the TV to show a code.
    fn ask(ip: IpAddr, port: u16, me: &Identity, name: &str) -> Did<Talk> {
        let mut t = Talk::open(ip, port, me)?;
        let hex = || Msg::new().n(1, 3).n(2, 6);
        t.send(&pairing(
            Msg::new().m(10, Msg::new().b(1, "atvremote").b(2, name)),
        ))?;
        let steps = [
            (11, Msg::new().m(20, Msg::new().m(1, hex()).n(3, 1))),
            (20, Msg::new().m(30, Msg::new().m(1, hex()).n(2, 1))),
            (31, Msg::new()),
        ];
        for (wait_for, then) in steps {
            let m = t.receive(Duration::from_secs(8))?.ok_or(Trouble::Off)?;
            if m.number(2) != 200 || !m.has(wait_for) {
                return Err(Trouble::no("The TV did not want to be paired."));
            }
            if !then.0.is_empty() {
                t.send(&pairing(then))?;
            }
        }
        Ok(t)
    }

    fn ready(&mut self) -> Did<&mut Talk> {
        match &mut self.stage {
            Stage::Ready(t) => Ok(t),
            Stage::Pairing(_) => Err(Trouble::Code),
        }
    }

    fn press(&mut self, code: u64) -> Did {
        self.ready()?
            .send(&Msg::new().m(10, Msg::new().n(1, code).n(2, 3)))
    }
}

impl Remote for Android {
    fn key(&mut self, k: Key) -> Did {
        self.press(match k {
            Key::Up => 19,
            Key::Down => 20,
            Key::Left => 21,
            Key::Right => 22,
            Key::Ok => 23,
            Key::Back => 4,
            Key::Home => 3,
            Key::Play => 85,
            Key::Rewind => 89,
            Key::Forward => 90,
            Key::Previous => 88,
            Key::Next => 87,
            Key::VolumeUp => 24,
            Key::VolumeDown => 25,
            Key::Mute => 164,
            Key::Power => 26,
            Key::Erase => 67,
            Key::Enter => 66,
        })
    }

    fn text(&mut self, s: &str) -> Did {
        if s.is_empty() {
            return Ok(());
        }
        let (ime, field) = self.state.field;
        let end = s.chars().count() as u64;
        let object = Msg::new().n(1, end).n(2, end).b(3, s);
        let edit = Msg::new().n(1, 1).m(2, object);
        self.ready()?
            .send(&Msg::new().m(21, Msg::new().n(1, ime).n(2, field).m(3, edit)))
    }

    fn apps(&mut self) -> Vec<App> {
        let app = |(id, name): (&str, &str)| App {
            id: id.to_owned(),
            name: name.to_owned(),
        };
        APPS.map(app).to_vec()
    }

    fn launch(&mut self, id: &str) -> Did {
        let link = format!("market://launch?id={id}");
        self.ready()?.send(&Msg::new().m(90, Msg::new().b(1, link)))
    }

    fn volume(&mut self) -> Option<Volume> {
        let (now, most, muted) = self.state.volume?;
        (most > 0).then(|| Volume {
            level: now as f32 / most as f32,
            muted,
        })
    }

    fn set_volume(&mut self, v: f32) -> Option<Did> {
        let (now, most, _) = self.state.volume.filter(|v| v.1 > 0)?;
        let to = (v.clamp(0.0, 1.0) * most as f32).round() as i64;
        let by = to - now as i64;
        let code = if by > 0 { 24 } else { 25 };
        // One step for one press. The TV tells the new volume after each.
        Some((0..by.unsigned_abs().min(100)).try_for_each(|_| self.press(code)))
    }

    fn code(&mut self, code: &str) -> Did {
        let Stage::Pairing(t) = &mut self.stage else {
            return Ok(());
        };
        let tv = t
            .wire
            .conn
            .peer_certificates()
            .and_then(|c| c.first())
            .map(|c| c.to_vec())
            .ok_or(Trouble::Off)?;
        let code = code.trim().to_uppercase();
        let proof = answer(&self.me.cert, &tv, &code)
            .ok_or_else(|| Trouble::no("That is not the code on the TV."))?;
        t.send(&pairing(Msg::new().m(40, Msg::new().b(1, proof))))?;
        let m = t.receive(Duration::from_secs(8))?.ok_or(Trouble::Off)?;
        if m.number(2) != 200 || !m.has(41) {
            return Err(Trouble::no("The TV did not take the code. Try again."));
        }
        let (t, state) = Self::enter(self.ip, self.ports.0, &self.me)?;
        self.stage = Stage::Ready(t);
        self.state = state;
        Ok(())
    }

    fn tick(&mut self) -> Did {
        match &mut self.stage {
            Stage::Ready(t) => {
                while let Some(m) = t.receive(Duration::from_millis(5))? {
                    if let Some(a) = self.state.hear(&m) {
                        t.send(&a)?;
                    }
                }
                Ok(())
            }
            Stage::Pairing(t) => {
                // Notices when somebody closed it on the TV.
                t.receive(Duration::from_millis(5))?;
                Err(Trouble::Code)
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[test]
    fn only_the_right_code_gives_a_proof() {
        let (a, b) = (Identity::new().unwrap(), Identity::new().unwrap());
        let (n, e) = numbers(&a.cert).unwrap();
        assert_eq!((n.len(), e.as_slice()), (256, &[1u8, 0, 1][..]));
        // The TV chooses the last four, and the first two come from the calculation.
        let mut h = Sha256::new();
        for c in [&a.cert, &b.cert] {
            let (n, e) = numbers(c).unwrap();
            h.update(n);
            h.update(e);
        }
        h.update([0xab, 0x12]);
        let want = h.finalize().to_vec();
        let code = format!("{:02X}AB12", want[0]);
        assert_eq!(answer(&a.cert, &b.cert, &code), Some(want.clone()));
        assert_eq!(
            answer(&a.cert, &b.cert, &format!("{:02X}AB13", want[0] ^ 1)),
            None
        );
        assert_eq!(answer(&a.cert, &b.cert, "12"), None);
        assert_eq!(answer(&a.cert, &b.cert, "ÄÄÄ"), None);
        assert_eq!(answer(&b.cert, &a.cert, "zzzzzz"), None);
    }

    #[test]
    fn it_answers_what_the_tv_asks() {
        let mut s = State::default();
        let hello = Msg::new().m(1, Msg::new().n(1, 0xffff));
        let a = s.hear(&hello).unwrap().msg(1).unwrap();
        assert_eq!(a.number(1), FEATURES);
        assert_eq!(a.msg(2).unwrap().text(5), "atvremote");
        let ping = Msg::new().m(8, Msg::new().n(1, 42));
        assert_eq!(s.hear(&ping).unwrap().msg(9).unwrap().number(1), 42);
        assert!(s
            .hear(&Msg::new().m(50, Msg::new().n(6, 25).n(7, 7)))
            .is_none());
        assert_eq!(s.volume, Some((7, 25, false)));
        let field = Msg::new().m(
            20,
            Msg::new().m(1, Msg::new().n(1, 5)).m(2, Msg::new().n(1, 3)),
        );
        s.hear(&field);
        assert_eq!(s.field, (5, 3));
    }
}

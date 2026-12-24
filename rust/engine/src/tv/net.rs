//! Ways to reach a TV: web requests, encrypted connections, and waking one that sleeps.

use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};

use super::{Did, Trouble};

pub struct Got {
    pub status: u16,
    pub body: String,
}

/// One web request to a TV. Nothing leaves the network at home.
pub fn http(method: &str, url: &str, headers: &[(&str, &str)], body: &str) -> Did<Got> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(6)))
        .timeout_connect(Some(Duration::from_secs(3)))
        .max_redirects(1)
        .proxy(None)
        .http_status_as_error(false)
        .build()
        .into();
    let mut req = ureq::http::Request::builder().method(method).uri(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let req = req
        .body(body.to_owned())
        .map_err(|_| Trouble::no("That address is wrong."))?;
    let mut got = agent.run(req).map_err(|e| {
        log::debug!("tv: {e}");
        Trouble::Off
    })?;
    let body = got
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .unwrap_or_default();
    Ok(Got {
        status: got.status().as_u16(),
        body,
    })
}

pub fn connect(ip: IpAddr, port: u16) -> Did<TcpStream> {
    let s = TcpStream::connect_timeout(&SocketAddr::new(ip, port), Duration::from_secs(3))
        .map_err(|_| Trouble::Off)?;
    let _ = s.set_nodelay(true);
    let _ = s.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(4)));
    Ok(s)
}

pub fn answers(ip: IpAddr, port: u16) -> bool {
    let to = SocketAddr::new(ip, port);
    TcpStream::connect_timeout(&to, Duration::from_millis(700)).is_ok()
}

/// TVs make their own certificates, so nobody can vouch for them. The connection is still encrypted,
/// and Android TVs prove with the code on their screen who they are.
#[derive(Debug)]
struct Anyone(Arc<rustls::crypto::CryptoProvider>);

impl ServerCertVerifier for Anyone {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let all = &self.0.signature_verification_algorithms;
        rustls::crypto::verify_tls12_signature(message, cert, dss, all)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let all = &self.0.signature_verification_algorithms;
        rustls::crypto::verify_tls13_signature(message, cert, dss, all)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

pub type Tls = StreamOwned<ClientConnection, TcpStream>;

/// What this computer shows to say who it is.
pub struct Own {
    pub cert: CertificateDer<'static>,
    pub key: PrivateKeyDer<'static>,
}

pub fn tls(ip: IpAddr, port: u16, own: Option<Own>) -> Did<Tls> {
    let bad = |e: rustls::Error| {
        log::debug!("tv: {e}");
        Trouble::no("The TV did not agree on a safe connection.")
    };
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let cfg = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(bad)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Anyone(provider)));
    let mut cfg = match own {
        Some(o) => cfg
            .with_client_auth_cert(vec![o.cert], o.key)
            .map_err(bad)?,
        None => cfg.with_no_client_auth(),
    };
    cfg.enable_sni = false;
    let conn =
        ClientConnection::new(Arc::new(cfg), ServerName::IpAddress(ip.into())).map_err(bad)?;
    let mut s = StreamOwned::new(conn, connect(ip, port)?);
    while s.conn.is_handshaking() {
        if let Err(e) = s.conn.complete_io(&mut s.sock) {
            log::debug!("tv: {e}");
            return Err(match e.kind() {
                ErrorKind::InvalidData => Trouble::no("The TV did not agree on a safe connection."),
                _ => Trouble::Off,
            });
        }
    }
    Ok(s)
}

/// What a read that ran into its time limit looks like.
pub fn just_waits(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}

/// The hardware address of a TV that is on, to wake it later.
pub fn mac_of(ip: IpAddr) -> Option<String> {
    let want = ip.to_string();
    #[cfg(target_os = "linux")]
    let table = std::fs::read_to_string("/proc/net/arp").ok()?;
    #[cfg(not(target_os = "linux"))]
    let table = {
        let mut c = std::process::Command::new("arp");
        c.args([if cfg!(windows) { "-a" } else { "-n" }, &want]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        String::from_utf8_lossy(&c.output().ok()?.stdout).into_owned()
    };
    mac_in(&table, &want)
}

fn mac_in(table: &str, ip: &str) -> Option<String> {
    let line = table.lines().find(|l| {
        l.split(|c: char| c.is_whitespace() || c == '(' || c == ')')
            .any(|w| w == ip)
    })?;
    line.split_whitespace().find_map(|w| {
        let parts: Vec<u8> = w
            .split(['-', ':'])
            .map(|p| u8::from_str_radix(p, 16))
            .collect::<Result<_, _>>()
            .ok()?;
        let real = parts.len() == 6 && parts.iter().any(|p| *p != 0) && parts != [255; 6];
        real.then(|| {
            let two: Vec<String> = parts.iter().map(|p| format!("{p:02x}")).collect();
            two.join(":")
        })
    })
}

/// The text of the first such tag. Good enough for the small files that TVs send.
pub fn tag(xml: &str, name: &str) -> Option<String> {
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i + 1..];
        let end = rest.find('>')?;
        let (head, body) = (&rest[..end], &rest[end + 1..]);
        let full = head.split_whitespace().next().unwrap_or_default();
        let short = full.rsplit(':').next().unwrap_or(full);
        if short == name && !head.ends_with('/') {
            let to = body.find(&format!("</{full}>"))?;
            return Some(plain(&body[..to]));
        }
    }
    None
}

/// `&amp;` and its friends as letters.
pub fn plain(s: &str) -> String {
    s.trim()
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// For the part of an address after the question mark.
pub fn quoted(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_addresses_are_read_on_every_system() {
        let linux =
            "IP address       HW type     Flags       HW address            Mask     Device\n\
            192.168.1.70     0x1         0x2         aa:0b:cc:dd:ee:ff     *        eth0\n\
            192.168.1.7      0x1         0x0         00:00:00:00:00:00     *        eth0\n";
        assert_eq!(
            mac_in(linux, "192.168.1.70").as_deref(),
            Some("aa:0b:cc:dd:ee:ff")
        );
        assert_eq!(mac_in(linux, "192.168.1.7"), None);
        let mac = "? (192.168.1.70) at a:b:cc:dd:ee:ff on en0 ifscope [ethernet]\n";
        assert_eq!(
            mac_in(mac, "192.168.1.70").as_deref(),
            Some("0a:0b:cc:dd:ee:ff")
        );
        let windows = "Interface: 192.168.1.2 --- 0x5\n  192.168.1.70          aa-0b-cc-dd-ee-ff     dynamic\n";
        assert_eq!(
            mac_in(windows, "192.168.1.70").as_deref(),
            Some("aa:0b:cc:dd:ee:ff")
        );
    }

    #[test]
    fn tags_are_found_with_any_prefix() {
        let x = "<?xml version=\"1.0\"?><root><u:name a=\"1\">Tom &amp; Ann</u:name><empty/><b>2</b></root>";
        assert_eq!(tag(x, "name").as_deref(), Some("Tom & Ann"));
        assert_eq!(tag(x, "b").as_deref(), Some("2"));
        assert_eq!(tag(x, "empty"), None);
        assert_eq!(quoted("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }
}

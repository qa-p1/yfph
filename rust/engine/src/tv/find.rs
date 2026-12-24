//! Looks for TVs in the network: they announce themselves in one of two ways.

use std::collections::{BTreeMap, HashMap};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde_json::Value;

use super::net::{answers, http, tag};
use super::{PlayerKind, RemoteKind, TvInfo};

const ASK: [&str; 4] = [
    "roku:ecp",
    "urn:schemas-upnp-org:device:MediaRenderer:1",
    "urn:samsung.com:device:RemoteControlReceiver:1",
    "urn:lge-com:service:webos-second-screen:1",
];
const CAST: &str = "_googlecast._tcp.local.";
const ANDROID: &str = "_androidtvremote2._tcp.local.";

/// Everything that is known about one address.
#[derive(Default, Debug)]
struct Seen {
    name: Option<String>,
    maker: String,
    serial: Option<String>,
    remote: Option<RemoteKind>,
    cast: Option<u16>,
    dlna: Option<(String, Option<String>)>,
}

/// Asks everyone in the network, and waits for as long as `wait` for answers.
pub fn look(wait: Duration) -> Vec<TvInfo> {
    let mdns = std::thread::spawn(move || by_name(wait));
    let mut all: BTreeMap<IpAddr, Seen> = BTreeMap::new();
    for (ip, places) in by_shout(wait) {
        for place in places {
            describe(ip, &place, all.entry(ip).or_default());
        }
    }
    for (ip, more) in mdns.join().unwrap_or_default() {
        let s = all.entry(ip).or_default();
        s.remote = s.remote.or(more.remote);
        s.cast = s.cast.or(more.cast);
        // The name that the person gave it is better than the one of the maker.
        s.name = more.name.or(s.name.take());
        s.serial = s.serial.take().or(more.serial);
    }
    all.into_iter()
        .filter_map(|(ip, s)| finish(ip, s))
        .collect()
}

/// A TV at an address that the person typed, for networks where nobody can shout.
pub fn at(ip: IpAddr) -> Option<TvInfo> {
    let mut s = Seen::default();
    if answers(ip, 8060) {
        describe(ip, &format!("http://{ip}:8060/"), &mut s);
        s.remote = Some(RemoteKind::Roku);
    } else if answers(ip, 8001) || answers(ip, 8002) {
        s.remote = Some(RemoteKind::Samsung);
    } else if answers(ip, 3001) || answers(ip, 3000) {
        s.remote = Some(RemoteKind::Lg);
    } else if answers(ip, 6466) {
        s.remote = Some(RemoteKind::Android);
    }
    if answers(ip, 8009) {
        s.cast = Some(8009);
    }
    finish(ip, s)
}

fn finish(ip: IpAddr, mut s: Seen) -> Option<TvInfo> {
    if s.remote.is_none() {
        let maker = s.maker.to_lowercase();
        if maker.contains("samsung") {
            s.remote = Some(RemoteKind::Samsung);
        } else if maker.contains("lg electronics") {
            s.remote = Some(RemoteKind::Lg);
        }
    }
    if s.remote == Some(RemoteKind::Samsung) {
        let got = http("GET", &format!("http://{ip}:8001/api/v2/"), &[], "").ok();
        match got.and_then(|g| serde_json::from_str::<Value>(&g.body).ok()) {
            Some(v) => {
                let d = &v["device"];
                s.name = d["name"].as_str().map(str::to_owned).or(s.name);
                s.serial = d["id"].as_str().map(str::to_owned).or(s.serial);
            }
            // A loudspeaker or a player of Samsung, not a TV.
            None if !answers(ip, 8002) => s.remote = None,
            None => {}
        }
    }
    let player = match (s.remote, s.cast, s.dlna) {
        (Some(RemoteKind::Roku), ..) => Some(PlayerKind::Roku),
        (_, Some(port), _) => Some(PlayerKind::Cast { port }),
        (_, _, Some((play, sound))) => Some(PlayerKind::Dlna { play, sound }),
        _ => None,
    };
    if s.remote.is_none() && player.is_none() {
        return None;
    }
    Some(TvInfo {
        id: s.serial.unwrap_or_else(|| ip.to_string()),
        name: s.name.unwrap_or_else(|| "TV".to_owned()),
        ip,
        remote: s.remote,
        player,
    })
}

fn own_addresses() -> Vec<Ipv4Addr> {
    yfph_core::offer::local_addrs()
        .into_iter()
        .filter_map(|a| match a {
            IpAddr::V4(v) if !v.is_loopback() => Some(v),
            _ => None,
        })
        .collect()
}

/// The older way: a shout to everyone, and each answers with the address of its description.
fn by_shout(wait: Duration) -> HashMap<IpAddr, Vec<String>> {
    let group = SocketAddrV4::new(Ipv4Addr::new(239, 255, 255, 250), 1900);
    let socks: Vec<UdpSocket> = own_addresses()
        .into_iter()
        .filter_map(|a| {
            let s = UdpSocket::bind((a, 0)).ok()?;
            let _ = s.set_multicast_ttl_v4(3);
            s.set_read_timeout(Some(Duration::from_millis(60))).ok()?;
            Some(s)
        })
        .collect();
    shout(&socks, SocketAddr::V4(group), wait)
}

fn shout(socks: &[UdpSocket], group: SocketAddr, wait: Duration) -> HashMap<IpAddr, Vec<String>> {
    let mut found: HashMap<IpAddr, Vec<String>> = HashMap::new();
    let from = Instant::now();
    let mut asked = 0;
    while from.elapsed() < wait && !socks.is_empty() {
        // Said twice, because such messages get lost.
        if asked == 0 || (asked == 1 && from.elapsed() > wait / 3) {
            asked += 1;
            for what in ASK {
                let msg = format!(
                    "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\n\
                     MAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {what}\r\n\r\n"
                );
                for s in socks {
                    let _ = s.send_to(msg.as_bytes(), group);
                }
            }
        }
        for s in socks {
            let mut buf = [0u8; 2_048];
            while let Ok((n, who)) = s.recv_from(&mut buf) {
                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                let Some(at) = header(&text, "location") else {
                    continue;
                };
                // The description must be where the answer came from.
                if ureq::http::Uri::try_from(at.as_str())
                    .is_ok_and(|u| u.host() == Some(&who.ip().to_string()))
                {
                    let all = found.entry(who.ip()).or_default();
                    if !all.contains(&at) && all.len() < 8 {
                        all.push(at);
                    }
                }
            }
        }
    }
    found
}

fn header(msg: &str, name: &str) -> Option<String> {
    msg.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case(name)
            .then(|| v.trim().to_owned())
    })
}

/// Reads who it is and where it can be asked to play.
fn describe(ip: IpAddr, place: &str, s: &mut Seen) {
    let Ok(got) = http("GET", place, &[], "") else {
        return;
    };
    let xml = got.body;
    let kind = tag(&xml, "deviceType").unwrap_or_default();
    let maker = tag(&xml, "manufacturer").unwrap_or_default();
    if s.maker.is_empty() || kind.contains("MediaRenderer") {
        s.maker = maker.clone();
    }
    if maker.eq_ignore_ascii_case("roku") || place.contains(":8060") {
        s.remote = Some(RemoteKind::Roku);
    }
    if kind.contains("RemoteControlReceiver") {
        s.remote = Some(RemoteKind::Samsung);
    }
    if let Some(n) = tag(&xml, "friendlyName") {
        s.name.get_or_insert(n);
    }
    if let Some(u) = tag(&xml, "UDN") {
        s.serial.get_or_insert(u);
    }
    let base = format!("http://{ip}:{}", port_of(place));
    let control = |service: &str| {
        xml.split("<service>")
            .skip(1)
            .find(|part| tag(part, "serviceType").is_some_and(|t| t.contains(service)))
            .and_then(|part| tag(part, "controlURL"))
            .map(|c| match c.strip_prefix('/') {
                Some(path) => format!("{base}/{path}"),
                None if c.starts_with("http://") => c,
                None => format!("{base}/{c}"),
            })
    };
    if let Some(play) = control("AVTransport") {
        // Loudspeakers are players as well, but nothing can be seen on them.
        if shows_pictures(&xml, control("ConnectionManager").as_deref()) {
            s.dlna = Some((play, control("RenderingControl")));
        }
    }
}

fn port_of(place: &str) -> u16 {
    ureq::http::Uri::try_from(place)
        .ok()
        .and_then(|u| u.port_u16())
        .unwrap_or(80)
}

fn shows_pictures(xml: &str, manager: Option<&str>) -> bool {
    let Some(at) = manager else {
        return !xml.to_lowercase().contains("speaker");
    };
    let service = "urn:schemas-upnp-org:service:ConnectionManager:1";
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope \
         xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body>\
         <u:GetProtocolInfo xmlns:u=\"{service}\"/></s:Body></s:Envelope>"
    );
    let action = format!("\"{service}#GetProtocolInfo\"");
    let headers = [
        ("Content-Type", "text/xml; charset=\"utf-8\""),
        ("SOAPACTION", action.as_str()),
    ];
    match http("POST", at, &headers, &body) {
        Ok(g) if g.status == 200 => g.body.contains("video/") || g.body.contains("image/"),
        _ => true,
    }
}

/// The newer way, by which Google's devices say their names.
fn by_name(wait: Duration) -> Vec<(IpAddr, Seen)> {
    let Ok(d) = ServiceDaemon::new() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let until = Instant::now() + wait;
    let all: Vec<_> = [ANDROID, CAST]
        .iter()
        .filter_map(|t| d.browse(t).ok().map(|r| (*t, r)))
        .collect();
    while Instant::now() < until {
        for (kind, r) in &all {
            while let Ok(e) = r.recv_timeout(Duration::from_millis(50)) {
                let ServiceEvent::ServiceResolved(info) = e else {
                    continue;
                };
                let text = |k: &str| info.get_property_val_str(k).map(str::to_owned);
                let mut s = Seen::default();
                if *kind == CAST {
                    // The first bit says whether it has a picture.
                    let can = text("ca").and_then(|c| c.parse::<u32>().ok());
                    if can.is_some_and(|c| c & 1 == 0) {
                        continue;
                    }
                    s.cast = Some(info.get_port());
                    s.name = text("fn");
                    s.serial = text("id");
                } else {
                    s.remote = Some(RemoteKind::Android);
                    let full = info.get_fullname();
                    s.name = full.split("._androidtv").next().map(str::to_owned);
                    s.serial = text("bt");
                }
                for ip in info.get_addresses_v4() {
                    let same = Seen {
                        name: s.name.clone(),
                        serial: s.serial.clone(),
                        ..Seen::default()
                    };
                    out.push((
                        IpAddr::V4(ip),
                        Seen {
                            remote: s.remote,
                            cast: s.cast,
                            ..same
                        },
                    ));
                }
            }
        }
    }
    let _ = d.shutdown();
    // Both names of one device: the one for casting is the one that the person chose.
    out.sort_by_key(|(_, s)| s.cast.is_none());
    let mut merged: BTreeMap<IpAddr, Seen> = BTreeMap::new();
    for (ip, s) in out {
        let m = merged.entry(ip).or_default();
        m.name = m.name.take().or(s.name);
        m.serial = m.serial.take().or(s.serial);
        m.remote = m.remote.or(s.remote);
        m.cast = m.cast.or(s.cast);
    }
    merged.into_iter().collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::tv::tests::Web;

    #[test]
    fn a_player_that_answers_a_shout_is_read() {
        let tv = Web::start(|req, _| {
            if req.starts_with("GET /about.xml") {
                (200, ABOUT.to_owned())
            } else if req.contains("/cm") {
                (200, "<Sink>http-get:*:video/mp4:*</Sink>".to_owned())
            } else {
                (404, String::new())
            }
        });
        // A device in the network that hears the shout.
        let ear = UdpSocket::bind("127.0.0.1:0").unwrap();
        let to = ear.local_addr().unwrap();
        let place = format!("http://127.0.0.1:{}/about.xml", tv.port);
        std::thread::spawn(move || {
            let mut buf = [0u8; 1_024];
            for _ in 0..4 {
                let (n, who) = ear.recv_from(&mut buf).unwrap();
                if String::from_utf8_lossy(&buf[..n]).contains("MediaRenderer") {
                    let elsewhere = "HTTP/1.1 200 OK\r\nLOCATION: http://10.9.9.9/x\r\n\r\n";
                    let msg = format!("HTTP/1.1 200 OK\r\nLocation: {place}\r\n\r\n");
                    ear.send_to(elsewhere.as_bytes(), who).unwrap();
                    ear.send_to(msg.as_bytes(), who).unwrap();
                }
            }
        });
        let me = UdpSocket::bind("127.0.0.1:0").unwrap();
        me.set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        let got = shout(&[me], to, Duration::from_millis(400));
        let (ip, places) = got.into_iter().next().unwrap();
        assert_eq!(places.len(), 1, "{places:?}");
        let mut s = Seen::default();
        describe(ip, &places[0], &mut s);
        let t = finish(ip, s).unwrap();
        assert_eq!(
            (t.name.as_str(), t.id.as_str()),
            ("Kitchen & bar", "uuid:77")
        );
        let base = format!("http://127.0.0.1:{}", tv.port);
        assert_eq!(
            t.player,
            Some(PlayerKind::Dlna {
                play: format!("{base}/av"),
                sound: Some(format!("{base}/rc")),
            })
        );
        assert_eq!(t.remote, None);
    }

    const ABOUT: &str = "<?xml version=\"1.0\"?><root><device>\
        <deviceType>urn:schemas-upnp-org:device:MediaRenderer:1</deviceType>\
        <friendlyName>Kitchen &amp; bar</friendlyName><manufacturer>Sony</manufacturer>\
        <UDN>uuid:77</UDN><serviceList>\
        <service><serviceType>urn:schemas-upnp-org:service:AVTransport:1</serviceType>\
        <controlURL>/av</controlURL></service>\
        <service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType>\
        <controlURL>rc</controlURL></service>\
        <service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType>\
        <controlURL>/cm</controlURL></service></serviceList></device></root>";
}

//! Made-up TVs that answer like real ones.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::dlna::Dlna;
use super::lg::Lg;
use super::roku::Roku;
use super::samsung::Samsung;
use super::ws::Ws;
use super::*;

pub const HERE: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// A small web server. It keeps the first line, the action and the body of everything it was asked.
pub struct Web {
    pub port: u16,
    pub asked: Arc<Mutex<Vec<String>>>,
}

impl Web {
    pub fn start(answer: impl Fn(&str, &str) -> (u16, String) + Send + 'static) -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let keep = Arc::clone(&asked);
        std::thread::spawn(move || {
            for c in l.incoming() {
                let Ok(c) = c else { return };
                let mut r = BufReader::new(&c);
                let (mut first, mut size) = (String::new(), 0);
                let mut action = String::new();
                r.read_line(&mut first).unwrap();
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                        break;
                    }
                    let low = line.to_lowercase();
                    if let Some(n) = low.strip_prefix("content-length:") {
                        size = n.trim().parse().unwrap();
                    }
                    if low.starts_with("soapaction:") {
                        action = line.trim().to_owned();
                    }
                }
                let mut body = vec![0; size];
                r.read_exact(&mut body).unwrap();
                let first = format!("{} {action}", first.trim());
                let body = String::from_utf8(body).unwrap();
                let (status, out) = answer(&first, &body);
                keep.lock().unwrap().push(format!("{first} {body}"));
                let _ = write!(
                    &c,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                    out.len()
                );
            }
        });
        Self { port, asked }
    }

    fn all(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

/// A web socket whose other side is played by `script`: it gets each message and gives answers.
fn socket(
    mut script: impl FnMut(&str, &Value) -> Vec<Value> + Send + 'static,
) -> (u16, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let heard: Arc<Mutex<Vec<String>>> = Arc::default();
    let keep = Arc::clone(&heard);
    let script = Arc::new(Mutex::new(move |p: &str, v: &Value| script(p, v)));
    std::thread::spawn(move || {
        for c in l.incoming() {
            let (keep, script) = (Arc::clone(&keep), Arc::clone(&script));
            std::thread::spawn(move || {
                let mut path = String::new();
                let mut ws = tungstenite::accept_hdr(
                    c.unwrap(),
                    |r: &tungstenite::handshake::server::Request, a| {
                        path = r.uri().to_string();
                        Ok(a)
                    },
                )
                .unwrap();
                let say = |ws: &mut tungstenite::WebSocket<_>, v: &Value| {
                    let answers = (script.lock().unwrap())(&path, v);
                    for a in answers {
                        ws.send(tungstenite::Message::text(a.to_string())).unwrap();
                    }
                };
                say(&mut ws, &Value::Null);
                while let Ok(m) = ws.read() {
                    let Ok(t) = m.into_text() else { continue };
                    keep.lock().unwrap().push(t.to_string());
                    let v = serde_json::from_str(&t).unwrap_or_default();
                    say(&mut ws, &v);
                }
            });
        }
    });
    (port, heard)
}

fn media() -> Media {
    Media {
        url: "http://10.0.0.2:5/k/a.mp4".into(),
        mime: "video/mp4".into(),
        title: "Tom & Ann".into(),
        live: false,
    }
}

#[test]
fn a_roku_takes_keys_letters_and_apps() {
    let tv = Web::start(|req, _| {
        let body = if req.contains("/query/apps") {
            "<apps>\n<app id=\"12\" type=\"appl\" version=\"4.1\">Netflix</app>\
             <app id=\"tvinput.hdmi1\">Tom &amp; PC</app></apps>"
        } else if req.contains("device-info") {
            "<device-info><power-mode>DisplayOff</power-mode></device-info>"
        } else {
            ""
        };
        (200, body.to_owned())
    });
    let mut r = Roku::at(format!("http://127.0.0.1:{}", tv.port));
    r.key(Key::Ok).unwrap();
    r.key(Key::Power).unwrap();
    r.text("a é").unwrap();
    let apps = r.apps();
    assert_eq!(apps.len(), 2);
    assert_eq!(
        (apps[1].id.as_str(), apps[1].name.as_str()),
        ("tvinput.hdmi1", "Tom & PC")
    );
    r.launch("12").unwrap();
    r.show(&media()).unwrap();
    let all = tv.all();
    let has = |s: &str| all.iter().any(|a| a.starts_with(s));
    assert!(has("POST /keypress/Select "));
    assert!(has("POST /keypress/PowerOn "));
    assert!(has("POST /keypress/Lit_%20 ") && has("POST /keypress/Lit_%C3%A9 "));
    assert!(has("POST /launch/12 "));
    assert!(
        has("POST /input/15985?t=v&u=http%3A%2F%2F10.0.0.2%3A5%2Fk%2Fa.mp4&"),
        "{all:?}"
    );

    // One that lets nobody in says where to change that, and one that is off is off.
    let shy = Web::start(|_, _| (403, String::new()));
    let mut r = Roku::at(format!("http://127.0.0.1:{}", shy.port));
    assert!(matches!(r.key(Key::Ok), Err(Trouble::No(w)) if w.contains("Control by mobile apps")));
    let mut off = Roku::at("http://127.0.0.1:9".to_owned());
    assert_eq!(off.key(Key::Ok), Err(Trouble::Off));
}

#[test]
fn a_player_by_the_standard_shows_a_film() {
    let tv = Web::start(|req, body| {
        if req.contains("#GetVolume") {
            return (200, "<x><CurrentVolume>28</CurrentVolume></x>".to_owned());
        }
        if req.contains("#GetMute") {
            return (200, "<x><CurrentMute>1</CurrentMute></x>".to_owned());
        }
        if req.contains("#GetPositionInfo") {
            return (200, "<x><RelTime>0:01:00</RelTime></x>".to_owned());
        }
        if body.contains(".mkv") {
            return (500, "<x><errorCode>714</errorCode></x>".to_owned());
        }
        (200, String::new())
    });
    let at = |p: &str| format!("http://127.0.0.1:{}/{p}", tv.port);
    let mut d = Dlna::new(at("av"), Some(at("rc")));
    d.show(&media()).unwrap();
    d.jump(-30.0).unwrap();
    d.set_volume(0.5).unwrap();
    let v = d.volume().unwrap();
    assert!((v.level - 0.28).abs() < 0.001 && v.muted);
    let all = tv.all();
    let set = all
        .iter()
        .find(|a| a.contains("#SetAVTransportURI"))
        .unwrap();
    assert!(set.contains("<CurrentURI>http://10.0.0.2:5/k/a.mp4</CurrentURI>"));
    // The description is text inside text, so it is escaped twice.
    assert!(set.contains("Tom &amp;amp; Ann"), "{set}");
    assert!(all.iter().any(|a| a.contains("<Target>0:00:30</Target>")));
    assert!(all
        .iter()
        .any(|a| a.contains("<DesiredVolume>50</DesiredVolume>")));
    let mut m = media();
    m.url = "http://10.0.0.2/a.mkv".into();
    assert!(matches!(d.show(&m), Err(Trouble::No(w)) if w.contains("kind of file")));
}

#[test]
fn a_samsung_asks_first_and_then_takes_keys() {
    let allowed = Arc::new(Mutex::new(false));
    let yes = Arc::clone(&allowed);
    let (port, heard) = socket(move |path, v| {
        assert!(path.contains("name=eWZwaA%3D%3D"), "{path}");
        let ok = json!({ "event": "ms.channel.connect", "data": { "token": "778899" } });
        if v.is_null() {
            return if path.contains("token=") {
                vec![ok]
            } else {
                vec![]
            };
        }
        if v["params"]["event"] == "ed.installedApp.get" {
            return vec![json!({ "event": "ed.installedApp.get", "data": { "data": [
                { "appId": "111", "name": "YouTube" }, { "appId": "9", "name": "Films" },
            ] } })];
        }
        // Any other message stands for the person who presses Allow.
        *yes.lock().unwrap() = true;
        vec![ok]
    });
    let mut tv = Samsung::on(HERE, port, false, port, "yfph", None).unwrap();
    assert_eq!(tv.key(Key::Up), Err(Trouble::Allow));
    assert_eq!(tv.tick(), Err(Trouble::Allow));
    assert_eq!(tv.secret(), None);
    tv.nudge();
    let from = std::time::Instant::now();
    while tv.apps().len() != 2 {
        let _ = tv.tick();
        assert!(from.elapsed() < Duration::from_secs(5));
    }
    assert_eq!(tv.secret().as_deref(), Some("778899"));
    assert_eq!(tv.apps()[0].name, "Films");
    tv.key(Key::Up).unwrap();
    tv.text("hé").unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let heard = heard.lock().unwrap().join("\n");
    assert!(heard.contains("\"DataOfCmd\":\"KEY_UP\""));
    assert!(heard.contains("\"Cmd\":\"aMOp\""), "{heard}");
}

#[test]
fn an_lg_is_paired_and_keys_have_their_own_socket() {
    let (keys, pressed) = socket(|_, _| vec![]);
    let (port, _) = socket(move |_, v| {
        let id = v["id"].clone();
        let ok = |p: Value| vec![json!({ "type": "response", "id": id.clone(), "payload": p })];
        match v["uri"].as_str().unwrap_or_default() {
            "" if v["type"] == "register" => {
                if v["payload"]["client-key"] == "old" {
                    return vec![json!({ "type": "registered", "id": "register", "payload": {} })];
                }
                assert!(v["payload"]["manifest"]["permissions"].is_array());
                vec![
                    json!({ "type": "response", "id": "register", "payload": { "pairingType": "PROMPT" } }),
                    json!({ "type": "registered", "id": "register", "payload": { "client-key": "new" } }),
                ]
            }
            "ssap://com.webos.service.networkinput/getPointerInputSocket" => ok(
                json!({ "socketPath": format!("ws://lgtv.local:{keys}/resources/x/netinput.sock") }),
            ),
            "ssap://com.webos.applicationManager/listLaunchPoints" => ok(json!({ "launchPoints": [
                { "id": "youtube", "title": "YouTube" }, { "id": "hdmi", "title": "HDMI 1" },
            ] })),
            "ssap://audio/getVolume" => {
                ok(json!({ "volumeStatus": { "volume": 12, "muteStatus": false } }))
            }
            "ssap://audio/setVolume" => ok(json!({ "returnValue": false })),
            _ => vec![],
        }
    });
    let ws = || Ws::open(HERE, port, false, "/").unwrap();
    let mut tv = Lg::over(HERE, ws(), None).unwrap();
    tv.tick().unwrap();
    assert_eq!(tv.secret().as_deref(), Some("new"));
    assert_eq!(tv.volume().unwrap().level, 0.12);
    assert_eq!(tv.apps()[0].id, "hdmi");
    tv.key(Key::Ok).unwrap();
    tv.key(Key::Back).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let got = pressed.lock().unwrap().clone();
    assert_eq!(
        got,
        ["type:button\nname:ENTER\n\n", "type:button\nname:BACK\n\n"]
    );
    assert!(matches!(tv.set_volume(0.4), Some(Err(Trouble::No(_)))));
    let mut again = Lg::over(HERE, ws(), Some("old".into())).unwrap();
    again.tick().unwrap();
    assert_eq!(again.secret().as_deref(), Some("old"));
}

/// Both ends of a pipe, so that a made-up Chromecast can sit at one of them.
fn pipe() -> (std::net::TcpStream, std::net::TcpStream) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let a = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
    (a, l.accept().unwrap().0)
}

impl super::cast::Wire for std::net::TcpStream {
    fn patience(&mut self, d: Duration) {
        self.set_read_timeout(Some(d)).unwrap();
    }
}

#[test]
fn a_chromecast_opens_its_player_and_shows_a_film() {
    let (here, mut there) = pipe();
    let heard: Arc<Mutex<Vec<(String, Value)>>> = Arc::default();
    let keep = Arc::clone(&heard);
    std::thread::spawn(move || {
        let (mut open, mut level) = (false, 0.4);
        loop {
            let mut size = [0; 4];
            if there.read_exact(&mut size).is_err() {
                return;
            }
            let mut b = vec![0; u32::from_be_bytes(size) as usize];
            there.read_exact(&mut b).unwrap();
            let m = proto::Msg::read(&b).unwrap();
            let v: Value = serde_json::from_str(&m.text(6)).unwrap();
            let (to, topic) = (m.text(3), m.text(4));
            keep.lock().unwrap().push((to.clone(), v.clone()));
            let mut say = |topic: &str, v: Value| {
                let m = proto::Msg::new()
                    .n(1, 0)
                    .b(2, to.clone())
                    .b(3, "yfph")
                    .b(4, topic)
                    .n(5, 0)
                    .b(6, v.to_string())
                    .bytes();
                there.write_all(&(m.len() as u32).to_be_bytes()).unwrap();
                there.write_all(&m).unwrap();
            };
            let kind = v["type"].as_str().unwrap();
            match kind {
                "GET_STATUS" | "LAUNCH" | "SET_VOLUME" if topic.ends_with("receiver") => {
                    open |= kind == "LAUNCH";
                    level = v["volume"]["level"].as_f64().unwrap_or(level);
                    let app =
                        json!({ "appId": "CC1AD845", "sessionId": "s", "transportId": "web-1" });
                    let apps = if open { json!([app]) } else { json!([]) };
                    // The TV also asks whether we are still there.
                    say(
                        "urn:x-cast:com.google.cast.tp.heartbeat",
                        json!({ "type": "PING" }),
                    );
                    say(
                        &topic,
                        json!({ "type": "RECEIVER_STATUS", "requestId": v["requestId"],
                        "status": { "applications": apps, "volume": { "level": level, "muted": false } } }),
                    );
                }
                "LOAD" if v["media"]["contentType"] == "video/x-matroska" => {
                    say(
                        &topic,
                        json!({ "type": "LOAD_FAILED", "requestId": v["requestId"] }),
                    );
                }
                "LOAD" | "PAUSE" | "SEEK" | "GET_STATUS" => {
                    say(
                        &topic,
                        json!({ "type": "MEDIA_STATUS", "requestId": v["requestId"],
                        "status": [{ "mediaSessionId": 4, "currentTime": 60.0, "playerState": "PLAYING" }] }),
                    );
                }
                _ => {}
            }
        }
    });
    let mut c = super::cast::Cast::over(Box::new(here)).unwrap();
    assert!((c.volume().unwrap().level - 0.4).abs() < 0.001);
    assert!(matches!(c.play(true), Err(Trouble::No(_))));
    c.show(&media()).unwrap();
    c.play(false).unwrap();
    c.jump(-10.0).unwrap();
    c.set_volume(0.7).unwrap();
    assert!((c.volume().unwrap().level - 0.7).abs() < 0.001);
    c.tick().unwrap();
    let mut m = media();
    m.mime = "video/x-matroska".into();
    assert!(matches!(c.show(&m), Err(Trouble::No(_))));
    let all = heard.lock().unwrap().clone();
    let one = |kind: &str| all.iter().find(|a| a.1["type"] == kind).unwrap().clone();
    let (to, load) = one("LOAD");
    assert_eq!(
        (to.as_str(), &load["media"]["contentId"]),
        ("web-1", &json!(media().url))
    );
    assert_eq!(one("PAUSE").1["mediaSessionId"], 4);
    assert_eq!(one("SEEK").1["currentTime"], 50.0);
    assert_eq!(one("PONG").1, json!({ "type": "PONG" }));
}

/// A made-up Android TV: a port for pairing and one for keys, which only takes a computer that it
/// was paired with.
mod android_tv {
    use super::*;
    use crate::tv::android::{answer, Android, Identity};
    use crate::tv::proto::{unframe, Msg};
    use rustls::pki_types::CertificateDer;
    use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
    use rustls::{ServerConfig, ServerConnection, StreamOwned};

    #[derive(Debug)]
    struct AnyClient(Arc<rustls::crypto::CryptoProvider>);
    impl ClientCertVerifier for AnyClient {
        fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
            &[]
        }
        fn verify_client_cert(
            &self,
            _: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: rustls::pki_types::UnixTime,
        ) -> Result<ClientCertVerified, rustls::Error> {
            Ok(ClientCertVerified::assertion())
        }
        fn verify_tls12_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            let all = &self.0.signature_verification_algorithms;
            rustls::crypto::verify_tls12_signature(m, c, d, all)
        }
        fn verify_tls13_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &rustls::DigitallySignedStruct,
        ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
            let all = &self.0.signature_verification_algorithms;
            rustls::crypto::verify_tls13_signature(m, c, d, all)
        }
        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }

    type Conn = StreamOwned<ServerConnection, std::net::TcpStream>;

    fn read(c: &mut Conn, buf: &mut Vec<u8>) -> Option<Msg> {
        loop {
            if let Some(m) = unframe(buf) {
                return Some(m);
            }
            let mut b = [0; 1_024];
            match c.read(&mut b) {
                Ok(n) if n > 0 => buf.extend(&b[..n]),
                _ => return None,
            }
        }
    }

    fn who(c: &Conn) -> Vec<u8> {
        c.conn.peer_certificates().unwrap()[0].to_vec()
    }

    struct Tv {
        remote: u16,
        pair: u16,
        code: Arc<Mutex<String>>,
        heard: Arc<Mutex<Vec<Msg>>>,
    }

    fn start() -> Tv {
        let me = Identity::new().unwrap();
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let own = me.own();
        let own_cert = own.cert.to_vec();
        let cfg = ServerConfig::builder_with_provider(Arc::clone(&provider))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_client_cert_verifier(Arc::new(AnyClient(provider)))
            .with_single_cert(vec![own.cert], own.key)
            .unwrap();
        let cfg = Arc::new(cfg);
        let known: Arc<Mutex<Vec<Vec<u8>>>> = Arc::default();
        let (code, heard) = (
            Arc::<Mutex<String>>::default(),
            Arc::<Mutex<Vec<Msg>>>::default(),
        );
        let ports: Vec<u16> = [true, false]
            .into_iter()
            .map(|pairing| {
                let l = TcpListener::bind("127.0.0.1:0").unwrap();
                let port = l.local_addr().unwrap().port();
                let (cfg, known, own_cert) =
                    (Arc::clone(&cfg), Arc::clone(&known), own_cert.clone());
                let (code, heard) = (Arc::clone(&code), Arc::clone(&heard));
                std::thread::spawn(move || {
                    for s in l.incoming() {
                        let conn = ServerConnection::new(Arc::clone(&cfg)).unwrap();
                        let mut c = StreamOwned::new(conn, s.unwrap());
                        while c.conn.is_handshaking() {
                            if c.conn.complete_io(&mut c.sock).is_err() {
                                break;
                            }
                        }
                        if c.conn.is_handshaking() {
                            continue;
                        }
                        let id = who(&c);
                        if pairing {
                            pair(&mut c, &own_cert, &id, &code, &known);
                        } else if known.lock().unwrap().contains(&id) {
                            remote(&mut c, &heard);
                        }
                    }
                });
                port
            })
            .collect();
        Tv {
            pair: ports[0],
            remote: ports[1],
            code,
            heard,
        }
    }

    fn pair(
        c: &mut Conn,
        own: &[u8],
        id: &[u8],
        code: &Mutex<String>,
        known: &Mutex<Vec<Vec<u8>>>,
    ) {
        let mut buf = Vec::new();
        while let Some(m) = read(c, &mut buf) {
            assert_eq!((m.number(1), m.number(2)), (2, 200));
            let ok = || Msg::new().n(1, 2).n(2, 200);
            let out = if let Some(p) = m.msg(10) {
                assert_eq!(p.text(1), "atvremote");
                ok().m(11, Msg::new().b(1, "TV"))
            } else if let Some(o) = m.msg(20) {
                assert_eq!((o.number(3), o.msg(1).unwrap().number(2)), (1, 6));
                ok().m(20, o)
            } else if m.has(30) {
                // The code whose first part fits to what both sides know.
                let right = (0..=255u8)
                    .map(|n| format!("{n:02X}C0DE"))
                    .find(|c| answer(id, own, c).is_some())
                    .unwrap();
                *code.lock().unwrap() = right;
                ok().m(31, Msg::new())
            } else {
                let proof = m.msg(40).unwrap().data(1).unwrap().to_vec();
                let right = answer(id, own, &code.lock().unwrap()).unwrap();
                if proof == right {
                    known.lock().unwrap().push(id.to_vec());
                    ok().m(41, Msg::new().b(1, proof))
                } else {
                    Msg::new().n(1, 2).n(2, 402)
                }
            };
            c.write_all(&out.framed()).unwrap();
        }
    }

    fn remote(c: &mut Conn, heard: &Mutex<Vec<Msg>>) {
        let mut buf = Vec::new();
        let say = |c: &mut Conn, m: Msg| c.write_all(&m.framed()).unwrap();
        say(c, Msg::new().m(1, Msg::new().n(1, 0x26f)));
        while let Some(m) = read(c, &mut buf) {
            if m.has(1) {
                say(c, Msg::new().m(2, Msg::new()));
            } else if m.has(2) {
                say(c, Msg::new().m(40, Msg::new().n(1, 1)));
                say(c, Msg::new().m(50, Msg::new().n(6, 25).n(7, 10)));
                say(c, Msg::new().m(8, Msg::new().n(1, 5)));
            }
            heard.lock().unwrap().push(m);
        }
    }

    #[test]
    fn it_shows_a_code_and_then_knows_this_computer() {
        let tv = start();
        let dir = std::env::temp_dir().join(format!("yfph_atv_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let open = || {
            Android::on(
                HERE,
                (tv.remote, tv.pair),
                Identity::load(&dir).unwrap(),
                "yfph",
            )
        };
        let mut r = open().unwrap();
        assert_eq!(r.key(Key::Ok), Err(Trouble::Code));
        assert_eq!(r.tick(), Err(Trouble::Code));
        assert!(matches!(r.code("000000"), Err(Trouble::No(_))));
        let code = tv.code.lock().unwrap().to_lowercase();
        r.code(&code).unwrap();
        r.key(Key::Ok).unwrap();
        for _ in 0..20 {
            r.tick().unwrap();
        }
        assert!((r.volume().unwrap().level - 0.4).abs() < 0.001);
        r.set_volume(0.48).unwrap().unwrap();
        r.launch("com.netflix.ninja").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let heard = tv.heard.lock().unwrap().clone();
        let keys: Vec<u64> = heard
            .iter()
            .filter_map(|m| m.msg(10))
            .map(|k| k.number(1))
            .collect();
        assert_eq!(keys, [23, 24, 24]);
        assert!(heard
            .iter()
            .any(|m| m.msg(9).is_some_and(|p| p.number(1) == 5)));
        assert!(heard.iter().any(|m| m
            .msg(90)
            .is_some_and(|l| l.text(1) == "market://launch?id=com.netflix.ninja")));
        drop(r);
        // The next time no code is needed.
        let mut r = open().unwrap();
        r.key(Key::Home).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}

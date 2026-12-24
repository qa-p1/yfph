//! Gives pictures, films and live screens to a TV, which fetches them itself.
//!
//! The address has a random key in it, so nobody else in the network finds the files.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rand::Rng;

use super::dlna::FEATURES;
use super::live::Live;

#[derive(Clone)]
enum Thing {
    File(PathBuf, String),
    Live(Arc<Live>),
}

type Things = Arc<Mutex<HashMap<String, Thing>>>;

pub struct Shelf {
    pub port: u16,
    things: Things,
    stop: Arc<AtomicBool>,
}

/// What a file is, by its ending. `None` for what no TV shows.
pub fn mime(name: &str) -> Option<&'static str> {
    let end = name.rsplit('.').next()?.to_lowercase();
    Some(match end.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        _ => return None,
    })
}

impl Shelf {
    pub fn open() -> std::io::Result<Self> {
        let listener = TcpListener::bind(("0.0.0.0", 0))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let (things, stop) = (Things::default(), Arc::new(AtomicBool::new(false)));
        let (t, s) = (Arc::clone(&things), Arc::clone(&stop));
        std::thread::Builder::new()
            .name("tv shelf".to_owned())
            .spawn(move || {
                while !s.load(Ordering::Relaxed) {
                    match listener.accept() {
                        Ok((c, _)) => {
                            let (t, s) = (Arc::clone(&t), Arc::clone(&s));
                            std::thread::spawn(move || {
                                if let Err(e) = answer(&c, &t, &s) {
                                    log::debug!("tv shelf: {e}");
                                }
                            });
                        }
                        Err(_) => std::thread::sleep(Duration::from_millis(30)),
                    }
                }
            })?;
        Ok(Self { port, things, stop })
    }

    fn put(&self, t: Thing) -> String {
        let key: String = rand::thread_rng()
            .sample_iter(rand::distributions::Alphanumeric)
            .take(22)
            .map(char::from)
            .collect();
        let mut g = self.things.lock().unwrap_or_else(|e| e.into_inner());
        g.clear();
        g.insert(key.clone(), t);
        key
    }

    /// Puts out one file in place of what was there. `to` is the TV.
    pub fn file(&self, path: PathBuf, mime: &str, to: IpAddr) -> Option<String> {
        let end = path.extension()?.to_string_lossy().into_owned();
        let key = self.put(Thing::File(path, mime.to_owned()));
        Some(format!(
            "http://{}:{}/{key}/yfph.{end}",
            facing(to)?,
            self.port
        ))
    }

    /// `parts`: as a list of parts, otherwise as one long stream.
    pub fn live(&self, live: Arc<Live>, parts: bool, to: IpAddr) -> Option<String> {
        let key = self.put(Thing::Live(live));
        let name = if parts { "live.m3u8" } else { "live.ts" };
        Some(format!("http://{}:{}/{key}/{name}", facing(to)?, self.port))
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The address of this computer on the side of the TV.
fn facing(to: IpAddr) -> Option<IpAddr> {
    let s = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    s.connect((to, 9)).ok()?;
    s.local_addr().ok().map(|a| a.ip())
}

fn answer(c: &TcpStream, things: &Things, stop: &AtomicBool) -> std::io::Result<()> {
    c.set_nonblocking(false)?;
    c.set_read_timeout(Some(Duration::from_secs(10)))?;
    c.set_write_timeout(Some(Duration::from_secs(30)))?;
    let _ = c.set_nodelay(true);
    let mut from = BufReader::new(c.take(16 * 1024));
    let mut first = String::new();
    from.read_line(&mut first)?;
    let mut range = None;
    loop {
        let mut line = String::new();
        if from.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("range") {
                range = v.trim().strip_prefix("bytes=").map(str::to_owned);
            }
        }
    }
    let mut words = first.split_whitespace();
    let (how, path) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let head = how == "HEAD";
    let mut parts = path.trim_start_matches('/').splitn(2, '/');
    let (key, name) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let thing = {
        let g = things.lock().unwrap_or_else(|e| e.into_inner());
        g.get(key).cloned()
    };
    let mut to = c;
    let always = "Connection: close\r\nServer: yfph\r\nAccess-Control-Allow-Origin: *\r\n";
    match thing {
        _ if how == "OPTIONS" => write!(
            to,
            "HTTP/1.1 204 No Content\r\n{always}Access-Control-Allow-Headers: *\r\n\r\n"
        ),
        Some(Thing::File(path, mime)) if matches!(how, "GET" | "HEAD") => {
            let mut f = std::fs::File::open(path)?;
            let size = f.metadata()?.len();
            let part = range.as_deref().map(|r| cut(r, size));
            let (status, from, to_) = match part {
                None => ("200 OK", 0, size),
                Some(Some((a, b))) => ("206 Partial Content", a, b),
                Some(None) => {
                    return write!(
                        to,
                        "HTTP/1.1 416 Range Not Satisfiable\r\n{always}\
                         Content-Range: bytes */{size}\r\nContent-Length: 0\r\n\r\n"
                    )
                }
            };
            write!(
                to,
                "HTTP/1.1 {status}\r\n{always}Content-Type: {mime}\r\nContent-Length: {}\r\n\
                 Accept-Ranges: bytes\r\n",
                to_ - from
            )?;
            if status.starts_with("206") {
                write!(to, "Content-Range: bytes {from}-{}/{size}\r\n", to_ - 1)?;
            }
            let way = if mime.starts_with("image/") {
                "Interactive"
            } else {
                "Streaming"
            };
            write!(
                to,
                "transferMode.dlna.org: {way}\r\ncontentFeatures.dlna.org: {FEATURES}\r\n\r\n"
            )?;
            if head {
                return Ok(());
            }
            f.seek(SeekFrom::Start(from))?;
            std::io::copy(&mut f.take(to_ - from), &mut to).map(|_| ())
        }
        Some(Thing::Live(l)) if name.ends_with(".m3u8") => {
            let list = l.list();
            write!(
                to,
                "HTTP/1.1 200 OK\r\n{always}Content-Type: application/x-mpegurl\r\n\
                 Cache-Control: no-cache\r\nContent-Length: {}\r\n\r\n",
                list.len()
            )?;
            if head {
                return Ok(());
            }
            to.write_all(list.as_bytes())
        }
        Some(Thing::Live(l)) if name == "live.ts" => {
            write!(
                to,
                "HTTP/1.1 200 OK\r\n{always}Content-Type: video/mpeg\r\nCache-Control: no-cache\r\n\
                 transferMode.dlna.org: Streaming\r\n\
                 contentFeatures.dlna.org: DLNA.ORG_OP=00;DLNA.ORG_CI=1;\
                 DLNA.ORG_FLAGS=8D700000000000000000000000000000\r\n\r\n"
            )?;
            if head {
                return Ok(());
            }
            let parts = l.follow();
            while !stop.load(Ordering::Relaxed) {
                match parts.recv_timeout(Duration::from_millis(500)) {
                    Ok(p) => to.write_all(&p)?,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
            }
            Ok(())
        }
        Some(Thing::Live(l)) => {
            let part = name
                .strip_suffix(".ts")
                .and_then(|n| n.parse().ok())
                .and_then(|n| l.part(n));
            let Some(p) = part else {
                return write!(
                    to,
                    "HTTP/1.1 404 Not Found\r\n{always}Content-Length: 0\r\n\r\n"
                );
            };
            write!(
                to,
                "HTTP/1.1 200 OK\r\n{always}Content-Type: video/mp2t\r\nContent-Length: {}\r\n\r\n",
                p.len()
            )?;
            if head {
                return Ok(());
            }
            to.write_all(&p)
        }
        _ => write!(
            to,
            "HTTP/1.1 404 Not Found\r\n{always}Content-Length: 0\r\n\r\n"
        ),
    }
}

/// `100-199`, `100-` or `-50` of a file: the first byte, and the one after the last.
fn cut(range: &str, size: u64) -> Option<(u64, u64)> {
    let (a, b) = range.split(',').next()?.trim().split_once('-')?;
    let (from, to) = match (a.is_empty(), b.is_empty()) {
        (true, _) => (size.saturating_sub(b.parse().ok()?), size),
        (_, true) => (a.parse().ok()?, size),
        _ => (
            a.parse().ok()?,
            b.parse::<u64>().ok()?.saturating_add(1).min(size),
        ),
    };
    (from < to).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn ask(url: &str, how: &str, more: &str) -> (String, Vec<u8>) {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, path) = rest.split_once('/').unwrap();
        let mut c = TcpStream::connect(host).unwrap();
        write!(c, "{how} /{path} HTTP/1.1\r\nHost: {host}\r\n{more}\r\n").unwrap();
        let mut all = Vec::new();
        c.read_to_end(&mut all).unwrap();
        let at = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (
            String::from_utf8_lossy(&all[..at]).into_owned(),
            all[at + 4..].to_vec(),
        )
    }

    #[test]
    fn a_tv_fetches_a_film_in_any_order_and_nobody_else_finds_it() {
        let path = std::env::temp_dir().join(format!("yfph_shelf_{}.mp4", std::process::id()));
        let data: Vec<u8> = (0..100_000u32).map(|i| i as u8).collect();
        std::fs::write(&path, &data).unwrap();
        let s = Shelf::open().unwrap();
        let tv = IpAddr::V4(Ipv4Addr::LOCALHOST);
        let url = s.file(path.clone(), "video/mp4", tv).unwrap();
        let (h, b) = ask(&url, "GET", "");
        assert!(h.starts_with("HTTP/1.1 200") && h.contains("Content-Type: video/mp4"));
        assert_eq!(b, data);
        let (h, b) = ask(&url, "GET", "Range: bytes=1000-1999\r\n");
        assert!(
            h.starts_with("HTTP/1.1 206") && h.contains("bytes 1000-1999/100000"),
            "{h}"
        );
        assert_eq!(b, data[1_000..2_000]);
        assert_eq!(ask(&url, "GET", "Range: bytes=-10\r\n").1, data[99_990..]);
        assert_eq!(
            ask(&url, "GET", "Range: bytes=99990-\r\n").1,
            data[99_990..]
        );
        assert!(ask(&url, "GET", "Range: bytes=200000-\r\n")
            .0
            .contains("416"));
        let (h, b) = ask(&url, "HEAD", "");
        assert!(h.contains("Content-Length: 100000") && b.is_empty());
        let wrong = format!("http://127.0.0.1:{}/guess/yfph.mp4", s.port);
        assert!(ask(&wrong, "GET", "").0.contains("404"));
        // The next one takes the place of the first.
        s.file(path.clone(), "video/mp4", tv).unwrap();
        assert!(ask(&url, "GET", "").0.contains("404"));
        std::fs::remove_file(path).unwrap();
    }
}

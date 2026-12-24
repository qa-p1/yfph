//! A page in the browser that uses the camera and the microphone like every other app does. It
//! proves that they work, because it knows nothing else of yfph.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::{failed, Done};

const PAGE: &str = include_str!("try_page.html");

/// The page stays for this long after it was last opened.
const STAYS: Duration = Duration::from_secs(600);

/// Where the page is served right now.
static AT: Mutex<Option<String>> = Mutex::new(None);

/// Opens the page. `what` is `camera` or `mic`.
pub fn show(what: &str) -> Done {
    super::open(&format!("{}{what}", address()?))
}

/// Starts serving, or answers where that happens already.
fn address() -> Result<String, yfph_core::model::AppFailure> {
    let mut at = AT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(a) = at.as_ref() {
        return Ok(a.clone());
    }
    let io = |e: std::io::Error| failed(format!("The test page did not open: {e}"));
    let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(io)?;
    l.set_nonblocking(true).map_err(io)?;
    // Browsers trust localhost with the camera, and nothing else without a certificate.
    let a = format!("http://localhost:{}/", l.local_addr().map_err(io)?.port());
    std::thread::Builder::new()
        .name("test page".to_owned())
        .spawn(move || serve(&l))
        .map_err(io)?;
    *at = Some(a.clone());
    Ok(a)
}

fn serve(l: &TcpListener) {
    let mut last = Instant::now();
    while last.elapsed() < STAYS {
        match l.accept() {
            Ok((s, _)) => {
                last = Instant::now();
                if let Err(e) = answer(s) {
                    log::debug!("test page: {e}");
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(60)),
        }
    }
    *AT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn answer(mut s: TcpStream) -> std::io::Result<()> {
    s.set_nonblocking(false)?;
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut asked = [0u8; 2_048];
    let n = s.read(&mut asked)?;
    let first = String::from_utf8_lossy(&asked[..n]);
    let path = first.split_whitespace().nth(1).unwrap_or("/");
    let (code, body) = match path {
        "/" | "/camera" | "/mic" => ("200 OK", PAGE),
        _ => ("404 Not Found", ""),
    };
    write!(
        s,
        "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_there_for_the_browser_and_nothing_else_is() {
        let a = address().expect("address");
        assert_eq!(address().expect("again"), a);
        let port = a.trim_end_matches('/').rsplit(':').next().expect("port");
        let get = |path: &str| {
            let mut s = TcpStream::connect(format!("127.0.0.1:{port}")).expect("connect");
            write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").expect("ask");
            let mut got = String::new();
            s.read_to_string(&mut got).expect("answer");
            got
        };
        assert!(get("/camera").contains("getUserMedia"));
        assert!(get("/../etc/passwd").starts_with("HTTP/1.1 404"));
    }
}

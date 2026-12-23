//! The web socket that Samsung and LG TVs listen on.

use std::io::{Read, Write};
use std::net::{IpAddr, TcpStream};
use std::time::Duration;

use serde_json::Value;
use tungstenite::{Message, WebSocket};

use super::net::{connect, just_waits, tls, Tls};
use super::{Did, Trouble};

pub enum Wire {
    Plain(TcpStream),
    Safe(Box<Tls>),
}

impl Wire {
    fn sock(&self) -> &TcpStream {
        match self {
            Self::Plain(s) => s,
            Self::Safe(s) => &s.sock,
        }
    }
}

impl Read for Wire {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(buf),
            Self::Safe(s) => s.read(buf),
        }
    }
}

impl Write for Wire {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(buf),
            Self::Safe(s) => s.write(buf),
        }
    }

    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Safe(s) => s.flush(),
        }
    }
}

pub struct Ws(WebSocket<Wire>);

impl Ws {
    pub fn open(ip: IpAddr, port: u16, safe: bool, path: &str) -> Did<Self> {
        let wire = if safe {
            Wire::Safe(Box::new(tls(ip, port, None)?))
        } else {
            Wire::Plain(connect(ip, port)?)
        };
        let scheme = if safe { "wss" } else { "ws" };
        let url = format!("{scheme}://{ip}:{port}{path}");
        match tungstenite::client::client(url.as_str(), wire) {
            Ok((ws, _)) => Ok(Self(ws)),
            Err(e) => {
                log::debug!("tv socket: {e}");
                Err(Trouble::Off)
            }
        }
    }

    pub fn send(&mut self, v: &Value) -> Did {
        self.send_text(v.to_string())
    }

    pub fn send_text(&mut self, s: String) -> Did {
        self.0.send(Message::text(s)).map_err(|_| Trouble::Off)
    }

    /// The next message, or `None` when none came in time.
    pub fn receive(&mut self, wait: Duration) -> Did<Option<Value>> {
        let wait = wait.max(Duration::from_millis(1));
        let _ = self.0.get_ref().sock().set_read_timeout(Some(wait));
        match self.0.read() {
            Ok(Message::Text(t)) => Ok(Some(serde_json::from_str(&t).unwrap_or_default())),
            Ok(Message::Close(_)) => Err(Trouble::Off),
            // Samsung sends some of its news as bytes.
            Ok(Message::Binary(b)) => Ok(Some(serde_json::from_slice(&b).unwrap_or_default())),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e)) if just_waits(&e) => Ok(None),
            Err(_) => Err(Trouble::Off),
        }
    }
}

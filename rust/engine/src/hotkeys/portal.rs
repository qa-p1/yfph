//! On Wayland only the desktop itself hears keys, and it tells yfph through its portal. The desktop
//! may ask the person, and may choose other keys.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

use super::{split, Fired, Hotkeys, Want};

const BUS: &str = "org.freedesktop.portal.Desktop";
const AT: &str = "/org/freedesktop/portal/desktop";
const KEYS: &str = "org.freedesktop.portal.GlobalShortcuts";
const NO: &str = "This desktop lets no app have keys for all programs.";

type Set = (Vec<Want>, mpsc::Sender<HashMap<String, String>>);

pub struct Keys {
    to: mpsc::Sender<Set>,
}

type Dict<'a> = HashMap<&'a str, Value<'a>>;

/// Calls a method of the portal and waits for its answer, which comes as a signal.
fn ask<B>(
    c: &Connection,
    method: &str,
    token: &str,
    body: &B,
) -> zbus::Result<HashMap<String, OwnedValue>>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let me = c
        .unique_name()
        .map(|n| n.trim_start_matches(':').replace('.', "_"))
        .unwrap_or_default();
    let path = format!("/org/freedesktop/portal/desktop/request/{me}/{token}");
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.freedesktop.portal.Request")?
        .member("Response")?
        .path(path)?
        .build();
    let mut answers = MessageIterator::for_match_rule(rule, c, Some(4))?;
    let p = Proxy::new(c, BUS, AT, KEYS)?;
    p.call_method(method, body)?;
    let m = answers
        .next()
        .ok_or_else(|| zbus::Error::Failure("no answer".into()))??;
    let (code, got): (u32, HashMap<String, OwnedValue>) = m.body().deserialize()?;
    if code == 0 {
        Ok(got)
    } else {
        Err(zbus::Error::Failure(format!("answer {code}")))
    }
}

/// `CTRL+ALT+m`, as the portal wants it.
fn trigger(keys: &[u16]) -> Option<String> {
    let (mods, key) = split(keys)?;
    let mut parts: Vec<String> = [(1, "CTRL"), (2, "SHIFT"), (4, "ALT"), (8, "LOGO")]
        .into_iter()
        .filter(|(b, _)| mods & b != 0)
        .map(|(_, n)| n.to_owned())
        .collect();
    let digit = |n: u16| char::from(b'0' + (n % 10) as u8).to_string();
    parts.push(match key {
        0x04..=0x1D => char::from(b'a' + (key - 4) as u8).to_string(),
        0x1E..=0x27 => digit(key - 0x1D),
        0x3A..=0x45 => format!("F{}", key - 0x39),
        0x28 => "Return".to_owned(),
        0x29 => "Escape".to_owned(),
        0x2B => "Tab".to_owned(),
        0x2C => "space".to_owned(),
        0x4A => "Home".to_owned(),
        0x4F => "Right".to_owned(),
        0x50 => "Left".to_owned(),
        0x51 => "Down".to_owned(),
        0x52 => "Up".to_owned(),
        _ => return None,
    });
    Some(parts.join("+"))
}

fn bind(c: &Connection, n: u32, all: &[Want]) -> zbus::Result<OwnedObjectPath> {
    let (a, b, s) = (
        format!("yfph_a{n}"),
        format!("yfph_b{n}"),
        format!("yfph_s{n}"),
    );
    let opts: Dict<'_> = HashMap::from([
        ("handle_token", Value::from(a.as_str())),
        ("session_handle_token", Value::from(s.as_str())),
    ]);
    let got = ask(c, "CreateSession", &a, &(opts,))?;
    let session = got
        .get("session_handle")
        .and_then(|v| String::try_from(v.clone()).ok())
        .ok_or_else(|| zbus::Error::Failure("no session".into()))?;
    let session = ObjectPath::try_from(session)?;
    let list: Vec<(&str, Dict<'_>)> = all
        .iter()
        .filter_map(|w| {
            let d = HashMap::from([
                ("description", Value::from(w.text.as_str())),
                ("preferred_trigger", Value::from(trigger(&w.keys)?)),
            ]);
            Some((w.id.as_str(), d))
        })
        .collect();
    let opts: Dict<'_> = HashMap::from([("handle_token", Value::from(b.as_str()))]);
    ask(c, "BindShortcuts", &b, &(&session, list, "", opts))?;
    Ok(session.into())
}

impl Keys {
    pub fn new(fired: Fired) -> Self {
        let (to, asks) = mpsc::channel::<Set>();
        std::thread::spawn(move || {
            let Ok(c) = Connection::session() else {
                while let Ok((all, answer)) = asks.recv() {
                    let _ = answer.send(all.into_iter().map(|w| (w.id, NO.to_owned())).collect());
                }
                return;
            };
            let heard = c.clone();
            std::thread::spawn(move || {
                let listen = || -> zbus::Result<MessageIterator> {
                    let rule = MatchRule::builder()
                        .msg_type(zbus::message::Type::Signal)
                        .interface(KEYS)?
                        .member("Activated")?
                        .build();
                    MessageIterator::for_match_rule(rule, &heard, Some(16))
                };
                let Ok(all) = listen() else {
                    return;
                };
                type Body = (OwnedObjectPath, String, u64, HashMap<String, OwnedValue>);
                for m in all.flatten() {
                    if let Ok((_, id, _, _)) = m.body().deserialize::<Body>() {
                        fired(&id);
                    }
                }
            });
            let mut session: Option<OwnedObjectPath> = None;
            let mut n = 0;
            while let Ok((all, answer)) = asks.recv() {
                if let Some(old) = session.take() {
                    if let Ok(p) = Proxy::new(&c, BUS, &old, "org.freedesktop.portal.Session") {
                        let _ = p.call_method("Close", &());
                    }
                }
                if all.is_empty() {
                    let _ = answer.send(HashMap::new());
                    continue;
                }
                n += 1;
                match bind(&c, n, &all) {
                    Ok(s) => {
                        session = Some(s);
                        let _ = answer.send(HashMap::new());
                    }
                    Err(e) => {
                        log::info!("hotkeys: {e}");
                        let _ =
                            answer.send(all.into_iter().map(|w| (w.id, NO.to_owned())).collect());
                    }
                }
            }
        });
        Self { to }
    }
}

impl Hotkeys for Keys {
    fn set(&mut self, all: &[Want]) -> HashMap<String, String> {
        let (tx, rx) = mpsc::channel();
        if self.to.send((all.to_vec(), tx)).is_err() {
            return HashMap::new();
        }
        // The desktop may still ask the person. That is no mistake.
        rx.recv_timeout(Duration::from_secs(3)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_written_for_the_portal() {
        assert_eq!(trigger(&[224, 226, 16]).as_deref(), Some("CTRL+ALT+m"));
        assert_eq!(trigger(&[227, 0x27]).as_deref(), Some("LOGO+0"));
        assert_eq!(trigger(&[225, 0x45]).as_deref(), Some("SHIFT+F12"));
        assert_eq!(trigger(&[4]), None);
    }
}

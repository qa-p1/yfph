//! The cable to an Android phone with USB debugging: no Wi-Fi and no shared network is needed.
//!
//! `adb`, which belongs to Android and runs on this computer when the person has it, tells which phones hang on a
//! cable. It is asked to open a door on each of them that leads to this computer: one for the link, and one for every
//! picture and sound. yfph speaks to it directly, and brings nothing of it along.
//!
//! Without USB debugging a phone can share its connection over the cable, and then the usual link goes over it
//! (`yfph_core::offer::cable_nets`).

use std::collections::{BTreeSet, VecDeque};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use yfph_core::offer::TUNNEL;

use crate::media::peer::CableHook;

/// Where `adb` listens.
pub const ADB: SocketAddr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 5037));

const WAIT: Duration = Duration::from_millis(600);
/// How long until `adb` is looked for again.
const AGAIN: Duration = Duration::from_secs(20);
/// Doors for pictures and sound that stay open. `adb` forgets all of them when the cable is pulled.
const DOORS: usize = 12;

#[derive(Default)]
struct Seen {
    adb: Option<SocketAddr>,
    phones: BTreeSet<String>,
    doors: VecDeque<u16>,
}

/// The phones on a cable now.
#[derive(Clone, Default)]
pub struct Cables(Arc<Mutex<Seen>>);

impl Cables {
    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Opens a port of the phones to the same port of this computer.
    pub fn door(&self) -> CableHook {
        let me = self.clone();
        Arc::new(move |port| {
            let (adb, phones, old) = {
                let mut g = me.seen();
                let Some(adb) = g.adb.filter(|_| !g.phones.is_empty()) else {
                    return false;
                };
                g.doors.push_back(port);
                let old = (g.doors.len() > DOORS).then(|| g.doors.pop_front());
                (adb, g.phones.clone(), old.flatten())
            };
            let mut open = false;
            for p in &phones {
                if let Some(old) = old {
                    let _ = ask(adb, p, &format!("reverse:killforward:tcp:{old}"));
                }
                match open_door(adb, p, port, port) {
                    Ok(()) => open = true,
                    Err(e) => log::warn!("cable: {e}"),
                }
            }
            open
        })
    }

    /// Follows what `adb` says about phones until this is dropped, and lets each of them find the link.
    pub fn follow(&self, adb: SocketAddr, link: u16) {
        let me = Arc::downgrade(&self.0);
        let begun = std::thread::Builder::new()
            .name("cable".to_owned())
            .spawn(move || {
                // Whoever has `adb` uses it for something, but it may not run yet.
                if adb == ADB && TcpStream::connect_timeout(&adb, WAIT).is_err() {
                    wake_adb();
                }
                while me.strong_count() > 0 {
                    if let Err(e) = listen(&me, adb, link) {
                        log::debug!("cable: {e}");
                    }
                    if let Some(seen) = me.upgrade() {
                        *Cables(seen).seen() = Seen::default();
                    }
                    std::thread::sleep(AGAIN);
                }
            });
        if let Err(e) = begun {
            log::warn!("cable: {e}");
        }
    }
}

/// Hears of every phone that comes and goes, until `adb` ends.
fn listen(me: &Weak<Mutex<Seen>>, adb: SocketAddr, link: u16) -> Result<()> {
    let mut s = dial(adb)?;
    say(&mut s, "host:track-devices")?;
    s.set_read_timeout(None)?;
    loop {
        let now = phones(&hear(&mut s)?);
        let Some(seen) = me.upgrade().map(Cables) else {
            return Ok(());
        };
        let new: Vec<String> = {
            let mut g = seen.seen();
            g.adb = Some(adb);
            let new = now.difference(&g.phones).cloned().collect();
            g.phones = now;
            new
        };
        for p in new {
            match open_door(adb, &p, TUNNEL.port(), link) {
                Ok(()) => log::info!("cable: a phone can come over it"),
                Err(e) => log::warn!("cable: {e}"),
            }
        }
    }
}

/// The phones that have allowed this computer, out of `adb`'s list.
fn phones(list: &str) -> BTreeSet<String> {
    list.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(name, state)| *state == "device" && !name.contains(':'))
        .map(|(name, _)| name.to_owned())
        .collect()
}

fn open_door(adb: SocketAddr, phone: &str, there: u16, here: u16) -> Result<()> {
    ask(
        adb,
        phone,
        &format!("reverse:forward:tcp:{there};tcp:{here}"),
    )
}

/// One order for one phone.
fn ask(adb: SocketAddr, phone: &str, what: &str) -> Result<()> {
    let mut s = dial(adb)?;
    say(&mut s, &format!("host:transport:{phone}"))?;
    say(&mut s, what)?;
    // The first yes means that the phone heard it, the second that it did it.
    yes(&mut s)
}

fn dial(adb: SocketAddr) -> Result<TcpStream> {
    let s = TcpStream::connect_timeout(&adb, WAIT)?;
    s.set_read_timeout(Some(WAIT))?;
    s.set_write_timeout(Some(WAIT))?;
    Ok(s)
}

fn say(s: &mut TcpStream, what: &str) -> Result<()> {
    write!(s, "{:04x}{what}", what.len())?;
    yes(s)
}

fn yes(s: &mut TcpStream) -> Result<()> {
    let mut word = [0u8; 4];
    s.read_exact(&mut word)?;
    if &word == b"OKAY" {
        return Ok(());
    }
    let why = hear(s).unwrap_or_default();
    Err(Error::other(format!("adb: {why}")))
}

fn hear(s: &mut TcpStream) -> Result<String> {
    let mut len = [0u8; 4];
    s.read_exact(&mut len)?;
    let bad = || Error::new(ErrorKind::InvalidData, "adb speaks another language");
    let len = std::str::from_utf8(&len).map_err(|_| bad())?;
    let len = usize::from_str_radix(len, 16).map_err(|_| bad())?;
    let mut body = vec![0u8; len];
    s.read_exact(&mut body)?;
    String::from_utf8(body).map_err(|_| bad())
}

/// Starts `adb` where the person has it.
fn wake_adb() {
    let name = if cfg!(windows) { "adb.exe" } else { "adb" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for (var, sdk) in [
        ("ANDROID_HOME", ""),
        ("LOCALAPPDATA", "Android/Sdk"),
        ("HOME", "Library/Android/sdk"),
        ("HOME", "Android/Sdk"),
    ] {
        if let Some(d) = std::env::var_os(var) {
            dirs.push(PathBuf::from(d).join(sdk).join("platform-tools"));
        }
    }
    let Some(adb) = dirs.iter().map(|d| d.join(name)).find(|f| f.is_file()) else {
        return;
    };
    let mut c = std::process::Command::new(adb);
    c.arg("start-server")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    if let Err(e) = c.status() {
        log::debug!("cable: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::time::Instant;

    /// Speaks as `adb` does: tells of phones, and writes down what it is asked.
    fn stand_in() -> (SocketAddr, mpsc::Receiver<String>, mpsc::Sender<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        let (heard, asked) = mpsc::channel();
        let (list, lists) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut lists = Some(lists);
            for s in l.incoming() {
                let mut s = s.unwrap();
                let first = hear(&mut s).unwrap();
                s.write_all(b"OKAY").unwrap();
                if first == "host:track-devices" {
                    let lists = lists.take().unwrap();
                    std::thread::spawn(move || {
                        for l in lists {
                            write!(s, "{:04x}{l}", l.len()).unwrap();
                        }
                    });
                    continue;
                }
                let then = hear(&mut s).unwrap();
                heard.send(format!("{first} {then}")).unwrap();
                s.write_all(b"OKAYOKAY").unwrap();
            }
        });
        (at, asked, list)
    }

    #[test]
    fn a_phone_on_the_cable_gets_a_door_to_the_link_and_to_every_picture() {
        let (adb, asked, list) = stand_in();
        let cables = Cables::default();
        let door = cables.door();
        assert!(!door(5000), "there is no phone yet");
        cables.follow(adb, 47_110);
        let next = || asked.recv_timeout(Duration::from_secs(5)).unwrap();

        // One phone has not said yes to this computer, and one hangs on the network and not on a cable.
        list.send("A1\tunauthorized\n10.0.0.2:5555\tdevice\n".to_owned())
            .unwrap();
        list.send("A1\tdevice\n10.0.0.2:5555\tdevice\n".to_owned())
            .unwrap();
        assert_eq!(
            next(),
            "host:transport:A1 reverse:forward:tcp:47119;tcp:47110"
        );
        assert!(door(5001));
        assert_eq!(
            next(),
            "host:transport:A1 reverse:forward:tcp:5001;tcp:5001"
        );

        list.send(String::new()).unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while door(5002) {
            assert!(Instant::now() < end, "the cable was pulled");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

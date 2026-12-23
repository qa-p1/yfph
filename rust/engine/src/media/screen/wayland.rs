//! Pictures from the helper `yfph-screen`, which talks to the desktop portal and PipeWire.

use std::io::{BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::Duration;

use super::{Bgra, Grab, ScreenError, ScreenSource};

/// The name of an extra screen that the desktop makes for a phone.
pub const EXTRA: &str = "extra";

/// Left, top, width and height.
type At = (i32, i32, u32, u32);

/// Where the chosen screen is, and where the extra one is. Only the portal knows.
static AT: Mutex<[Option<At>; 2]> = Mutex::new([None, None]);

pub fn place(s: &ScreenSource) -> Option<At> {
    let extra = matches!(s, ScreenSource::Display(id) if id == EXTRA);
    AT.lock().unwrap_or_else(|e| e.into_inner())[usize::from(extra)]
}

struct Helper {
    extra: bool,
    child: Child,
    /// Closing it ends the helper.
    ack: Option<ChildStdin>,
    lines: Receiver<String>,
    mapped: Option<Mapped>,
    token_file: PathBuf,
}

struct Mapped {
    path: String,
    at: *const u8,
    len: usize,
}

impl Mapped {
    fn open(path: &str) -> std::io::Result<Self> {
        let f = std::fs::File::open(format!("/dev/shm{path}"))?;
        // Nobody else opens it, and this way nothing stays behind after a crash.
        let _ = std::fs::remove_file(format!("/dev/shm{path}"));
        let len = f.metadata()?.len() as usize;
        // SAFETY: a new read-only mapping of a file that is `len` bytes; the result is checked.
        let at = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ,
                libc::MAP_SHARED,
                f.as_raw_fd(),
                0,
            )
        };
        if at == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        Ok(Self {
            path: path.to_owned(),
            at: at.cast(),
            len,
        })
    }

    fn data(&self) -> &[u8] {
        // SAFETY: the mapping is `len` bytes and lives as long as `self`. The helper writes only
        // after it was told that the picture is done with.
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: `at` and `len` are from `mmap`.
        unsafe { libc::munmap(self.at.cast_mut().cast(), self.len) };
    }
}

fn program() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| Some(p.parent()?.join("yfph-screen")))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("yfph-screen"))
}

/// The portal gives a token, so that it asks only the first time.
fn token_file(extra: bool) -> PathBuf {
    let base = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("yfph")
        .join(if extra { "screen-extra" } else { "screen" })
}

pub fn open(s: &ScreenSource) -> Result<Box<dyn Grab>, ScreenError> {
    let extra = matches!(s, ScreenSource::Display(id) if id == EXTRA);
    let token_file = token_file(extra);
    let mut c = Command::new(program());
    if extra {
        c.arg("--virtual");
    }
    if let Ok(t) = std::fs::read_to_string(&token_file) {
        c.args(["--token", t.trim()]);
    }
    let failed = |e: std::io::Error| ScreenError::Failed(format!("yfph-screen: {e}"));
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    let (Some(ack), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(ScreenError::Failed("yfph-screen has no pipes".to_owned()));
    };
    let (tx, lines) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    Ok(Box::new(Helper {
        extra,
        child,
        ack: Some(ack),
        lines,
        mapped: None,
        token_file,
    }))
}

impl Grab for Helper {
    fn next(
        &mut self,
        wait: Duration,
        take: &mut dyn FnMut(Bgra<'_>),
    ) -> Result<bool, ScreenError> {
        let line = match self.lines.recv_timeout(wait) {
            Ok(l) => l,
            // The person may still be choosing.
            Err(RecvTimeoutError::Timeout) => return Ok(false),
            Err(RecvTimeoutError::Disconnected) => {
                let code = self.child.wait().ok().and_then(|s| s.code());
                return Err(match code {
                    Some(3) => ScreenError::NoPermission,
                    Some(0) => ScreenError::Gone,
                    _ => {
                        ScreenError::Failed("this desktop has no screen sharing portal".to_owned())
                    }
                });
            }
        };
        let mut words = line.split(' ');
        match words.next() {
            Some("token") => {
                if let (Some(t), Some(dir)) = (words.next(), self.token_file.parent()) {
                    let _ = std::fs::create_dir_all(dir);
                    let _ = std::fs::write(&self.token_file, t);
                }
                Ok(false)
            }
            Some("at") => {
                let n: Vec<i32> = words.filter_map(|w| w.parse().ok()).collect();
                if let &[x, y, w, h] = n.as_slice() {
                    let mut g = AT.lock().unwrap_or_else(|e| e.into_inner());
                    g[usize::from(self.extra)] = Some((x, y, w.max(0) as u32, h.max(0) as u32));
                }
                Ok(false)
            }
            Some("pic") => {
                let path = words.next().unwrap_or_default().to_owned();
                let n: Vec<usize> = words.filter_map(|w| w.parse().ok()).collect();
                let &[width, height, stride] = n.as_slice() else {
                    return Ok(false);
                };
                if self.mapped.as_ref().is_none_or(|m| m.path != path) {
                    self.mapped = Mapped::open(&path)
                        .map_err(|e| log::warn!("screen memory: {e}"))
                        .ok();
                }
                let whole = stride >= width * 4 && height > 0;
                if let Some(m) = self.mapped.as_ref().filter(|_| whole) {
                    take(Bgra {
                        width,
                        height,
                        stride,
                        data: m.data(),
                    });
                }
                if let Some(a) = self.ack.as_mut() {
                    let _ = a.write_all(b".").and_then(|()| a.flush());
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.ack = None;
        for _ in 0..50 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

//! X11: the screen through shared memory, windows through Composite, the pointer drawn on top.
//! Wayland: the portal asks the person which screen to show, and the helper `yfph-screen` hands
//! over what PipeWire gives.

use std::time::{Duration, Instant};

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
use x11rb::protocol::damage::{ConnectionExt as _, ReportLevel};
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shm::ConnectionExt as _;
use x11rb::protocol::xfixes::ConnectionExt as _;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, ImageFormat, Window};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

use super::{AppWindow, Bgra, Display, Grab, ScreenError, ScreenSource};

pub fn open(s: &ScreenSource) -> Result<Box<dyn Grab>, ScreenError> {
    if on_wayland() {
        return super::wayland::open(s);
    }
    X11::open(s).map(|x| Box::new(x) as Box<dyn Grab>)
}

pub fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

fn failed(e: impl std::fmt::Display) -> ScreenError {
    ScreenError::Failed(e.to_string())
}

fn connect() -> Option<(RustConnection, usize)> {
    std::env::var_os("DISPLAY").filter(|d| !d.is_empty())?;
    x11rb::connect(None).ok()
}

pub fn displays() -> Vec<Display> {
    let Some((c, n)) = connect() else {
        return Vec::new();
    };
    let screen = &c.setup().roots[n];
    let monitors = c
        .randr_get_monitors(screen.root, true)
        .ok()
        .and_then(|r| r.reply().ok())
        .map(|r| r.monitors)
        .unwrap_or_default();
    let mut all: Vec<Display> = monitors
        .iter()
        .map(|m| {
            let name = c
                .get_atom_name(m.name)
                .ok()
                .and_then(|r| r.reply().ok())
                .map(|r| String::from_utf8_lossy(&r.name).into_owned())
                .unwrap_or_default();
            Display {
                id: name.clone(),
                name,
                x: m.x.into(),
                y: m.y.into(),
                width: m.width.into(),
                height: m.height.into(),
                main: m.primary,
            }
        })
        .collect();
    if all.is_empty() {
        all.push(Display {
            id: "screen".to_owned(),
            name: "Screen".to_owned(),
            x: 0,
            y: 0,
            width: screen.width_in_pixels.into(),
            height: screen.height_in_pixels.into(),
            main: true,
        });
    }
    if !all.iter().any(|d| d.main) {
        all[0].main = true;
    }
    all
}

struct Names<'a> {
    c: &'a RustConnection,
}

impl Names<'_> {
    fn atom(&self, name: &str) -> Atom {
        self.c
            .intern_atom(true, name.as_bytes())
            .ok()
            .and_then(|r| r.reply().ok())
            .map_or(0, |r| r.atom)
    }

    fn numbers(&self, w: Window, what: &str) -> Vec<u32> {
        let a = self.atom(what);
        if a == 0 {
            return Vec::new();
        }
        self.c
            .get_property(false, w, a, AtomEnum::ANY, 0, 4_096)
            .ok()
            .and_then(|r| r.reply().ok())
            .and_then(|r| r.value32().map(Iterator::collect))
            .unwrap_or_default()
    }

    fn text(&self, w: Window, a: Atom) -> String {
        if a == 0 {
            return String::new();
        }
        self.c
            .get_property(false, w, a, AtomEnum::ANY, 0, 1_024)
            .ok()
            .and_then(|r| r.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).into_owned())
            .unwrap_or_default()
    }
}

pub fn windows() -> Vec<AppWindow> {
    // On Wayland only the portal knows the windows.
    if on_wayland() {
        return Vec::new();
    }
    let Some((c, n)) = connect() else {
        return Vec::new();
    };
    let root = c.setup().roots[n].root;
    let names = Names { c: &c };
    let (long, class) = (names.atom("_NET_WM_NAME"), names.atom("WM_CLASS"));
    let mut out = Vec::new();
    for w in names.numbers(root, "_NET_CLIENT_LIST") {
        let mut title = names.text(w, long);
        if title.is_empty() {
            title = names.text(w, AtomEnum::WM_NAME.into());
        }
        if title.is_empty() {
            continue;
        }
        let Some((x, y, width, height)) = rect(&c, root, w) else {
            continue;
        };
        let app = names
            .text(w, class)
            .split('\0')
            .rfind(|s| !s.is_empty())
            .unwrap_or_default()
            .to_owned();
        out.push(AppWindow {
            id: w.to_string(),
            title,
            app,
            x,
            y,
            width,
            height,
        });
    }
    out
}

/// Asks the window manager to move a window.
pub fn move_window(id: &str, x: i32, y: i32, width: u32, height: u32) {
    use x11rb::protocol::xproto::{ClientMessageEvent, ConfigureWindowAux, EventMask};
    let Some((c, n)) = connect() else { return };
    let Ok(w) = id.parse::<Window>() else { return };
    let root = c.setup().roots[n].root;
    let names = Names { c: &c };
    // A window that fills its screen would stay there.
    let state = names.atom("_NET_WM_STATE");
    let across = names.atom("_NET_WM_STATE_MAXIMIZED_HORZ");
    let down = names.atom("_NET_WM_STATE_MAXIMIZED_VERT");
    let off = ClientMessageEvent::new(32, w, state, [0, across, down, 1, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    let _ = c.send_event(false, root, mask, off);
    let to = ConfigureWindowAux::new()
        .x(x)
        .y(y)
        .width(width)
        .height(height);
    let _ = c.configure_window(w, &to);
    let _ = c.flush();
}

fn rect(c: &RustConnection, root: Window, w: Window) -> Option<(i32, i32, u32, u32)> {
    let g = c.get_geometry(w).ok()?.reply().ok()?;
    let at = c.translate_coordinates(w, root, 0, 0).ok()?.reply().ok()?;
    Some((
        at.dst_x.into(),
        at.dst_y.into(),
        g.width.into(),
        g.height.into(),
    ))
}

/// Memory that this program and the X server both see.
struct Shared {
    at: *mut u8,
    len: usize,
    id: i32,
    seg: u32,
}

impl Shared {
    fn new(c: &RustConnection, len: usize) -> Option<Self> {
        // A server on another machine cannot see our memory.
        c.extension_information(x11rb::protocol::shm::X11_EXTENSION_NAME)
            .ok()??;
        // SAFETY: a new private segment; the result is checked before use.
        let id = unsafe { libc::shmget(libc::IPC_PRIVATE, len, libc::IPC_CREAT | 0o600) };
        if id < 0 {
            return None;
        }
        // SAFETY: `id` is the segment made above.
        let at = unsafe { libc::shmat(id, std::ptr::null(), 0) };
        let ok = at as isize != -1;
        let seg = c.generate_id().ok()?;
        let seen = ok
            && c.shm_attach(seg, id as u32, false)
                .ok()
                .is_some_and(|r| r.check().is_ok());
        // Marked now, so that the system frees it even when this program is killed.
        // SAFETY: `id` is ours; attached memory stays until it is detached.
        unsafe { libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut()) };
        if !seen {
            if ok {
                // SAFETY: `at` came from `shmat` and is not used again.
                unsafe { libc::shmdt(at) };
            }
            return None;
        }
        Some(Self {
            at: at.cast(),
            len,
            id,
            seg,
        })
    }

    fn data(&self) -> &[u8] {
        // SAFETY: the segment has `len` bytes and lives as long as `self`. The server writes to it
        // only while a request is answered, and we wait for the answer.
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = self.id;
        // SAFETY: `at` came from `shmat` and nobody has a slice of it any more.
        unsafe { libc::shmdt(self.at.cast()) };
    }
}

struct X11 {
    c: RustConnection,
    root: Window,
    /// The window to take, or the root for a screen.
    target: Window,
    part: (i16, i16, u16, u16),
    window: bool,
    memory: Option<Shared>,
    copy: Vec<u8>,
    damage: Option<u32>,
    pointer: (i16, i16),
    cursor: Option<Cursor>,
    last: Option<Instant>,
}

struct Cursor {
    serial: u32,
    w: usize,
    h: usize,
    hot: (i32, i32),
    /// Red, green, blue and see-through, already multiplied.
    argb: Vec<u32>,
}

impl X11 {
    fn open(s: &ScreenSource) -> Result<Self, ScreenError> {
        let (c, n) = connect().ok_or_else(|| failed("no X server"))?;
        let screen = &c.setup().roots[n];
        let root = screen.root;
        if !matches!(screen.root_depth, 24 | 32) {
            return Err(failed("the screen has too few colours"));
        }
        let (target, part, window) = match s {
            ScreenSource::Display(id) => {
                let all = displays();
                let d = super::pick(&all, id).ok_or(ScreenError::Gone)?;
                (
                    root,
                    (d.x as i16, d.y as i16, d.width as u16, d.height as u16),
                    false,
                )
            }
            ScreenSource::Window(id) => {
                let w: Window = id.parse().map_err(|_| ScreenError::Gone)?;
                let g = c
                    .get_geometry(w)
                    .map_err(failed)?
                    .reply()
                    .map_err(|_| ScreenError::Gone)?;
                // Keeps the picture whole while other windows cover it.
                let _ = c.composite_query_version(0, 4).map(|r| r.reply());
                let _ = c.composite_redirect_window(w, Redirect::AUTOMATIC);
                (w, (0, 0, g.width, g.height), true)
            }
        };
        let _ = c.xfixes_query_version(5, 0).map(|r| r.reply());
        let damage = (|| {
            c.damage_query_version(1, 1).ok()?.reply().ok()?;
            let id = c.generate_id().ok()?;
            c.damage_create(id, target, ReportLevel::NON_EMPTY)
                .ok()?
                .check()
                .ok()?;
            Some(id)
        })();
        let mut me = Self {
            c,
            root,
            target,
            part,
            window,
            memory: None,
            copy: Vec::new(),
            damage,
            pointer: (i16::MIN, i16::MIN),
            cursor: None,
            last: None,
        };
        me.memory = Shared::new(&me.c, me.size());
        me.grab()?;
        Ok(me)
    }

    fn size(&self) -> usize {
        usize::from(self.part.2) * usize::from(self.part.3) * 4
    }

    /// Something was drawn since the last time.
    fn changed(&mut self) -> bool {
        let Some(id) = self.damage else { return true };
        let mut any = false;
        while let Ok(Some(e)) = self.c.poll_for_event() {
            any |= matches!(e, Event::DamageNotify(_));
        }
        if any {
            let _ = self
                .c
                .damage_subtract(id, x11rb::NONE, x11rb::NONE)
                .map(|r| r.check());
        }
        any
    }

    fn grab(&mut self) -> Result<(), ScreenError> {
        let (x, y, w, h) = self.part;
        let from = if self.window {
            let id = self.c.generate_id().map_err(failed)?;
            match self
                .c
                .composite_name_window_pixmap(self.target, id)
                .map_err(failed)?
                .check()
            {
                Ok(()) => id,
                Err(_) => self.target,
            }
        } else {
            self.target
        };
        let r = if let Some(m) = &self.memory {
            self.c
                .shm_get_image(from, x, y, w, h, !0, ImageFormat::Z_PIXMAP.into(), m.seg, 0)
                .map_err(failed)?
                .reply()
                .map(|_| ())
        } else {
            self.c
                .get_image(ImageFormat::Z_PIXMAP, from, x, y, w, h, !0)
                .map_err(failed)?
                .reply()
                .map(|r| self.copy = r.data)
        };
        if from != self.target {
            let _ = self.c.free_pixmap(from).map(|r| r.check());
        }
        r.map_err(|_| ScreenError::Gone)?;
        if let Some(m) = &self.memory {
            self.copy.clear();
            self.copy.extend_from_slice(&m.data()[..self.size()]);
        }
        Ok(())
    }

    fn draw_pointer(&mut self) {
        let shape = self
            .c
            .xfixes_get_cursor_image()
            .ok()
            .and_then(|r| r.reply().ok());
        if let Some(r) = shape {
            if self.cursor.as_ref().map(|c| c.serial) != Some(r.cursor_serial) {
                self.cursor = Some(Cursor {
                    serial: r.cursor_serial,
                    w: r.width.into(),
                    h: r.height.into(),
                    hot: (r.xhot.into(), r.yhot.into()),
                    argb: r.cursor_image,
                });
            }
        }
        let Some(c) = &self.cursor else { return };
        let (_, _, w, h) = self.part;
        let (w, h) = (i32::from(w), i32::from(h));
        let (px, py) = (i32::from(self.pointer.0), i32::from(self.pointer.1));
        for (i, &p) in c.argb.iter().enumerate() {
            let x = px - c.hot.0 + (i % c.w.max(1)) as i32;
            let y = py - c.hot.1 + (i / c.w.max(1)) as i32;
            let a = p >> 24;
            if a == 0 || x < 0 || y < 0 || x >= w || y >= h || i / c.w.max(1) >= c.h {
                continue;
            }
            let at = (y * w + x) as usize * 4;
            for (n, px) in self.copy[at..at + 3].iter_mut().enumerate() {
                let own = (p >> (n * 8)) & 255;
                *px = (own + u32::from(*px) * (255 - a) / 255).min(255) as u8;
            }
        }
    }

    fn pointer_now(&self) -> Option<(i16, i16)> {
        let p = self.c.query_pointer(self.root).ok()?.reply().ok()?;
        if !self.window {
            return Some((p.root_x - self.part.0, p.root_y - self.part.1));
        }
        let at = self
            .c
            .translate_coordinates(self.root, self.target, p.root_x, p.root_y)
            .ok()?
            .reply()
            .ok()?;
        Some((at.dst_x, at.dst_y))
    }
}

impl Grab for X11 {
    fn next(
        &mut self,
        wait: Duration,
        take: &mut dyn FnMut(Bgra<'_>),
    ) -> Result<bool, ScreenError> {
        let end = Instant::now() + wait;
        loop {
            // The size of a window or screen may be another now.
            if self
                .last
                .is_none_or(|t| t.elapsed() > Duration::from_millis(500))
            {
                let now = if self.window {
                    let g = self
                        .c
                        .get_geometry(self.target)
                        .map_err(failed)?
                        .reply()
                        .map_err(|_| ScreenError::Gone)?;
                    (0, 0, g.width, g.height)
                } else {
                    let g = self
                        .c
                        .get_geometry(self.root)
                        .map_err(failed)?
                        .reply()
                        .map_err(failed)?;
                    let (x, y, w, h) = self.part;
                    if i32::from(x) + i32::from(w) > i32::from(g.width)
                        || i32::from(y) + i32::from(h) > i32::from(g.height)
                    {
                        return Err(failed("the screen changed its size"));
                    }
                    self.part
                };
                if now != self.part {
                    self.part = now;
                    self.memory = Shared::new(&self.c, self.size());
                }
                if self.last.is_none() {
                    self.last = Some(Instant::now());
                    return self.hand_over(take);
                }
                self.last = Some(Instant::now());
            }
            let moved = self.pointer_now().is_some_and(|p| p != self.pointer);
            if self.changed() || moved {
                return self.hand_over(take);
            }
            if Instant::now() >= end {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

impl X11 {
    fn hand_over(&mut self, take: &mut dyn FnMut(Bgra<'_>)) -> Result<bool, ScreenError> {
        self.grab()?;
        if let Some(p) = self.pointer_now() {
            self.pointer = p;
        }
        self.draw_pointer();
        let (_, _, w, h) = self.part;
        take(Bgra {
            width: w.into(),
            height: h.into(),
            stride: usize::from(w) * 4,
            data: &self.copy,
        });
        Ok(true)
    }
}

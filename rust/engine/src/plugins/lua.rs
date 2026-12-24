//! Runs the Lua file of a plugin on a thread of its own. Lua gets only what is given to it here:
//! no files, programs or network, unless the plugin names it and the person allowed it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::net::{IpAddr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use mlua::{
    Function, HookTriggers, Lua, LuaOptions, LuaSerdeExt, MultiValue, StdLib, Table, Value,
    Variadic, VmState,
};
use serde_json::json;

use yfph_core::model::JsonMap;

use super::Manifest;

/// How long Lua itself may work in one call. Waiting for a lamp to answer does not count.
const MOST_TIME: Duration = Duration::from_millis(50);
const MOST_MEMORY: usize = 64 * 1024 * 1024;
/// After this nobody waits any more.
const GIVE_UP: Duration = Duration::from_secs(12);
const MOST_FILE: u64 = 4 * 1024 * 1024;

/// What a plugin can reach, once it may.
pub trait Outside: Send + Sync {
    /// `to` is the address to connect to instead of looking the host up again.
    fn http(
        &self,
        method: &str,
        url: &str,
        host: Option<&str>,
        body: &str,
        kind: &str,
    ) -> Result<String, String>;
    fn program(&self, name: &str, args: &[String]) -> Result<(), String>;
    fn own(&self, what: &str) -> Result<(), String>;
    fn keys(&self, codes: &[u16]);
    fn sound(&self, id: &str) -> Result<(), String>;
    /// One of its triggers happened.
    fn happened(&self, plugin: &str, event: &str);
}

enum Ask {
    Step(String, JsonMap, mpsc::Sender<Result<(), String>>),
}

/// The running Lua file of one plugin. It ends when this is dropped.
pub struct Machine {
    name: String,
    to: Mutex<mpsc::Sender<Ask>>,
    dead: Arc<Mutex<Option<String>>>,
}

impl Machine {
    pub fn start(
        m: &Manifest,
        code: &str,
        dir: &Path,
        settings: BTreeMap<String, String>,
        outside: Arc<dyn Outside>,
    ) -> Result<Arc<Self>, String> {
        let (to, asks) = mpsc::channel();
        let (ready, is_ready) = mpsc::channel();
        let dead = Arc::new(Mutex::new(None));
        let me = Arc::new(Self {
            name: m.name.clone(),
            to: Mutex::new(to),
            dead: Arc::clone(&dead),
        });
        let (m, code, dir) = (m.clone(), code.to_owned(), dir.to_owned());
        std::thread::Builder::new()
            .name(format!("plugin-{}", m.id))
            .spawn(move || {
                let b = match Sandbox::new(&m, &dir, settings, outside).and_then(|b| {
                    b.call(|lua| lua.load(&code).set_name("=main.lua").exec())?;
                    Ok(b)
                }) {
                    Ok(b) => {
                        let _ = ready.send(Ok(()));
                        b
                    }
                    Err(e) => {
                        let _ = ready.send(Err(e));
                        return;
                    }
                };
                if let Some(why) = b.live(&asks) {
                    log::warn!("plugin {}: {why}", m.id);
                    *dead.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
                }
            })
            .map_err(|e| e.to_string())?;
        is_ready
            .recv_timeout(GIVE_UP)
            .unwrap_or_else(|_| Err("It hangs while it starts.".to_owned()))?;
        Ok(me)
    }

    pub fn step(&self, step: &str, args: &JsonMap) -> Result<(), String> {
        let stopped = || {
            let why = self.dead.lock().unwrap_or_else(|e| e.into_inner()).clone();
            why.unwrap_or_else(|| format!("{} was stopped.", self.name))
        };
        let (tx, rx) = mpsc::channel();
        self.to
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(Ask::Step(step.to_owned(), args.clone(), tx))
            .map_err(|_| stopped())?;
        match rx.recv_timeout(GIVE_UP) {
            Ok(got) => got,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(format!("{} does not answer.", self.name)),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(stopped()),
        }
    }
}

/// How long the running call may still work.
#[derive(Clone)]
struct Clock {
    until: Rc<Cell<Instant>>,
    late: Rc<Cell<bool>>,
}

impl Clock {
    /// Work that happens outside of Lua is not its fault.
    fn outside<T>(&self, work: impl FnOnce() -> T) -> T {
        let from = Instant::now();
        let got = work();
        self.until.set(self.until.get() + from.elapsed());
        got
    }
}

struct Timer {
    every: Duration,
    next: Instant,
    f: Function,
}

struct Sandbox {
    lua: Lua,
    clock: Clock,
    steps: Rc<RefCell<BTreeMap<String, Function>>>,
    timers: Rc<RefCell<Vec<Timer>>>,
}

type Got<T> = mlua::Result<T>;

fn no<T>(why: impl Into<String>) -> Got<T> {
    Err(mlua::Error::RuntimeError(why.into()))
}

/// The first line of an error, without the list of calls that nobody understands.
fn short(e: &mlua::Error) -> String {
    match e {
        mlua::Error::CallbackError { cause, .. } => short(cause),
        mlua::Error::MemoryError(_) => "It used more than 64 MB.".to_owned(),
        _ => e
            .to_string()
            .lines()
            .next()
            .unwrap_or_default()
            .trim_start_matches("runtime error: ")
            .trim_start_matches("syntax error: ")
            .to_owned(),
    }
}

/// `ctrl+shift+m` as USB codes.
fn key_codes(s: &str) -> Option<Vec<u16>> {
    s.to_lowercase()
        .split('+')
        .map(|k| {
            let k = k.trim();
            let one = k.chars().next().filter(|_| k.chars().count() == 1);
            Some(match (k, one) {
                (_, Some(c @ 'a'..='z')) => 4 + (c as u16 - 'a' as u16),
                (_, Some('0')) => 39,
                (_, Some(c @ '1'..='9')) => 30 + (c as u16 - '1' as u16),
                ("ctrl", _) => 224,
                ("shift", _) => 225,
                ("alt" | "option", _) => 226,
                ("win" | "cmd" | "super", _) => 227,
                ("enter", _) => 40,
                ("esc", _) => 41,
                ("backspace", _) => 42,
                ("tab", _) => 43,
                ("space", _) => 44,
                ("home", _) => 74,
                ("pageup", _) => 75,
                ("delete", _) => 76,
                ("end", _) => 77,
                ("pagedown", _) => 78,
                ("right", _) => 79,
                ("left", _) => 80,
                ("down", _) => 81,
                ("up", _) => 82,
                _ => {
                    let n: u16 = k.strip_prefix('f')?.parse().ok()?;
                    (1..=12).contains(&n).then_some(57 + n)?
                }
            })
        })
        .collect()
}

fn at_home(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_link_local(),
        IpAddr::V6(v) => {
            (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// The address to use for `url`, and the host it had, if the permissions allow it.
fn reach(permissions: &[String], url: &str) -> Result<(String, Option<String>), String> {
    let (scheme, rest) = url
        .split_once("://")
        .filter(|(s, _)| *s == "http" || *s == "https")
        .ok_or("An address starts with http:// or https://.")?;
    let (at, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    if at.contains('@') {
        return Err("An address with a name and password in it is not allowed.".to_owned());
    }
    let (host, port) = match at.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() && !p.contains(']') => (
            h,
            p.parse::<u16>()
                .map_err(|_| "That address has a wrong port.")?,
        ),
        _ => (at, if scheme == "https" { 443 } else { 80 }),
    };
    let named = |p: &String| {
        p.strip_prefix("network:")
            .is_some_and(|h| h.eq_ignore_ascii_case(host))
    };
    if permissions.iter().any(named) {
        return Ok((url.to_owned(), None));
    }
    if !permissions.iter().any(|p| p == "home") {
        return Err(format!("It may not talk to {host}."));
    }
    if scheme != "http" {
        return Err("Devices at home are reached with http://.".to_owned());
    }
    let ip = (host.trim_matches(['[', ']']), port)
        .to_socket_addrs()
        .map_err(|_| format!("{host} was not found in your network."))?
        .map(|a| a.ip())
        .find(at_home)
        .ok_or_else(|| format!("{host} is not in your own network."))?;
    // The checked address is used, so that a name cannot point somewhere else a moment later.
    let ip = match ip {
        IpAddr::V6(v) => format!("[{v}]"),
        IpAddr::V4(v) => v.to_string(),
    };
    Ok((format!("http://{ip}:{port}{path}"), Some(at.to_owned())))
}

/// The real place of a file, if it is in a folder that is allowed.
fn allowed_file(permissions: &[String], own: &Path, name: &str) -> Result<PathBuf, String> {
    let full = |p: &str| match p.strip_prefix('~') {
        Some(rest) => dirs::home_dir()
            .unwrap_or_default()
            .join(rest.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(p),
    };
    let at = full(name);
    // The file may not be there yet, but its folder is.
    let (up, file) = at
        .parent()
        .zip(at.file_name())
        .ok_or("That is not a file.")?;
    let up = std::fs::canonicalize(up).map_err(|_| format!("{} is not there.", up.display()))?;
    let real = up.join(file);
    let real = std::fs::canonicalize(&real).unwrap_or(real);
    let fits = |dir: &Path| std::fs::canonicalize(dir).is_ok_and(|d| real.starts_with(d));
    let ok = permissions
        .iter()
        .filter_map(|p| p.strip_prefix("folder:"))
        .any(|d| fits(&full(d)));
    if ok {
        Ok(real)
    } else if fits(own) {
        Err("A plugin cannot change its own files.".to_owned())
    } else {
        Err(format!("It may not open {name}."))
    }
}

impl Sandbox {
    fn new(
        m: &Manifest,
        dir: &Path,
        settings: BTreeMap<String, String>,
        outside: Arc<dyn Outside>,
    ) -> Result<Self, String> {
        let libs = StdLib::STRING | StdLib::TABLE | StdLib::MATH | StdLib::UTF8;
        let lua = Lua::new_with(libs, LuaOptions::default()).map_err(|e| short(&e))?;
        lua.set_memory_limit(MOST_MEMORY).map_err(|e| short(&e))?;
        let clock = Clock {
            until: Rc::new(Cell::new(Instant::now())),
            late: Rc::new(Cell::new(false)),
        };
        let me = Self {
            lua,
            clock,
            steps: Rc::default(),
            timers: Rc::default(),
        };
        me.fill(m, dir, settings, outside).map_err(|e| short(&e))?;
        Ok(me)
    }

    fn fill(
        &self,
        m: &Manifest,
        dir: &Path,
        settings: BTreeMap<String, String>,
        outside: Arc<dyn Outside>,
    ) -> Got<()> {
        let lua = &self.lua;
        let g = lua.globals();
        // Loading more code or files is not part of a plugin.
        for name in ["load", "loadstring", "loadfile", "dofile", "collectgarbage"] {
            g.set(name, Value::Nil)?;
        }
        // An error that ends a call for good cannot be caught.
        let late = Rc::clone(&self.clock.late);
        let is_late = lua.create_function(move |_, ()| Ok(late.get()))?;
        lua.load(
            r#"
            local late, raw, rawx = ...
            local function pass(ok, ...)
                if not ok and late() then error((...), 0) end
                return ok, ...
            end
            pcall = function(f, ...) return pass(raw(f, ...)) end
            xpcall = function(f, h, ...) return pass(rawx(f, h, ...)) end
            "#,
        )
        .call::<()>((
            is_late,
            g.get::<Function>("pcall")?,
            g.get::<Function>("xpcall")?,
        ))?;
        let name = m.id.clone();
        let print = lua.create_function(move |lua, all: MultiValue| {
            let mut line = String::new();
            for v in all {
                if let Some(s) = lua.coerce_string(v)? {
                    line.push_str(&s.to_string_lossy());
                    line.push(' ');
                }
            }
            log::info!("plugin {name}: {}", line.trim_end());
            Ok(())
        })?;
        g.set("print", print)?;

        let y = lua.create_table()?;
        let (steps, known) = (Rc::clone(&self.steps), m.steps.clone());
        y.set(
            "on",
            lua.create_function(move |_, (id, f): (String, Function)| {
                if !known.iter().any(|s| s.id == id) {
                    return no(format!("plugin.json has no step called {id}."));
                }
                steps.borrow_mut().insert(id, f);
                Ok(())
            })?,
        )?;
        let timers = Rc::clone(&self.timers);
        y.set(
            "every",
            lua.create_function(move |_, (secs, f): (f64, Function)| {
                let mut all = timers.borrow_mut();
                if all.len() >= 8 {
                    return no("A plugin has at most eight timers.");
                }
                let every = Duration::from_secs_f64(secs.clamp(1.0, 86_400.0));
                all.push(Timer {
                    every,
                    next: Instant::now() + every,
                    f,
                });
                Ok(())
            })?,
        )?;
        y.set(
            "setting",
            lua.create_function(move |_, id: String| {
                Ok(settings.get(&id).filter(|s| !s.is_empty()).cloned())
            })?,
        )?;
        let (out, id, known) = (Arc::clone(&outside), m.id.clone(), m.triggers.clone());
        y.set(
            "trigger",
            lua.create_function(move |_, event: String| {
                if !known.iter().any(|t| t.id == event) {
                    return no(format!("plugin.json has no trigger called {event}."));
                }
                out.happened(&id, &event);
                Ok(())
            })?,
        )?;
        y.set(
            "json",
            lua.create_function(|lua, text: String| {
                match serde_json::from_str::<serde_json::Value>(&text) {
                    Ok(v) => lua.to_value(&v),
                    Err(_) => no("That is not JSON."),
                }
            })?,
        )?;
        y.set(
            "text",
            lua.create_function(|lua, v: Value| {
                let v: serde_json::Value = lua.from_value(v)?;
                Ok(v.to_string())
            })?,
        )?;
        self.fill_net(m, &y, &outside)?;
        self.fill_computer(m, &y, &outside)?;
        self.fill_files(m, dir, &y)?;
        g.set("yfph", y)
    }

    fn fill_net(&self, m: &Manifest, y: &Table, outside: &Arc<dyn Outside>) -> Got<()> {
        let may = m.permissions.clone();
        let (out, clock) = (Arc::clone(outside), self.clock.clone());
        let go = move |method: &str, url: &str, body: &str, kind: &str| -> Got<String> {
            let got = clock.outside(|| {
                let (at, host) = reach(&may, url)?;
                out.http(method, &at, host.as_deref(), body, kind)
            });
            got.or_else(no)
        };
        let go = Rc::new(go);
        let get = Rc::clone(&go);
        y.set(
            "get",
            self.lua
                .create_function(move |_, url: String| get("GET", &url, "", ""))?,
        )?;
        type Send = (String, String, Option<String>, Option<String>);
        y.set(
            "send",
            self.lua
                .create_function(move |_, (method, url, body, kind): Send| {
                    let method = method.to_uppercase();
                    if !["GET", "POST", "PUT", "DELETE", "PATCH"].contains(&method.as_str()) {
                        return no("Use GET, POST, PUT, PATCH or DELETE.");
                    }
                    let kind = kind.unwrap_or_else(|| "application/json".to_owned());
                    go(&method, &url, &body.unwrap_or_default(), &kind)
                })?,
        )
    }

    fn fill_computer(&self, m: &Manifest, y: &Table, outside: &Arc<dyn Outside>) -> Got<()> {
        let lua = &self.lua;
        let has = |p: &str| m.permissions.iter().any(|x| x == p);
        let deny = |what: &'static str| {
            lua.create_function(move |_, _: MultiValue| -> Got<()> {
                no(format!(
                    "It may not {what}. Its plugin.json does not ask for it."
                ))
            })
        };
        let out = Arc::clone(outside);
        y.set(
            "keys",
            if has("keys") {
                lua.create_function(move |_, keys: String| match key_codes(&keys) {
                    Some(c) => {
                        out.keys(&c);
                        Ok(())
                    }
                    None => no(format!("{keys} are no keys that yfph knows.")),
                })?
            } else {
                deny("press keys")?
            },
        )?;
        let (out, clock) = (Arc::clone(outside), self.clock.clone());
        y.set(
            "sound",
            if has("sounds") {
                lua.create_function(move |_, id: String| {
                    clock.outside(|| out.sound(&id)).or_else(no)
                })?
            } else {
                deny("play sounds")?
            },
        )?;
        for (name, options) in [
            (
                "mic",
                [
                    ("mute", "mute_on"),
                    ("unmute", "mute_off"),
                    ("toggle", "mute"),
                ],
            ),
            (
                "camera",
                [
                    ("on", "camera_on"),
                    ("off", "camera_off"),
                    ("toggle", "camera"),
                ],
            ),
        ] {
            let (out, clock) = (Arc::clone(outside), self.clock.clone());
            let f = if has(name) {
                lua.create_function(move |_, what: String| {
                    let Some((_, act)) = options.iter().find(|(o, _)| *o == what) else {
                        return no(format!("yfph.{name} does not know {what}."));
                    };
                    clock.outside(|| out.own(act)).or_else(no)
                })?
            } else {
                deny(if name == "mic" {
                    "use the mic"
                } else {
                    "use the camera"
                })?
            };
            y.set(name, f)?;
        }
        let (out, clock) = (Arc::clone(outside), self.clock.clone());
        let may: Vec<String> = m
            .permissions
            .iter()
            .filter_map(|p| p.strip_prefix("program:").map(str::to_owned))
            .collect();
        y.set(
            "run",
            lua.create_function(move |_, (name, args): (String, Variadic<String>)| {
                if !may.contains(&name) {
                    return no(format!("It may not start {name}."));
                }
                clock.outside(|| out.program(&name, &args)).or_else(no)
            })?,
        )
    }

    fn fill_files(&self, m: &Manifest, dir: &Path, y: &Table) -> Got<()> {
        let lua = &self.lua;
        let (may, own, clock) = (m.permissions.clone(), dir.to_owned(), self.clock.clone());
        y.set(
            "read",
            lua.create_function(move |lua, name: String| {
                let got = clock.outside(|| {
                    let at = allowed_file(&may, &own, &name)?;
                    let size =
                        std::fs::metadata(&at).map_err(|_| format!("{name} is not there."))?;
                    if size.len() > MOST_FILE {
                        return Err(format!("{name} is larger than 4 MB."));
                    }
                    std::fs::read(&at).map_err(|e| e.to_string())
                });
                match got {
                    Ok(bytes) => lua.create_string(&bytes),
                    Err(e) => no(e),
                }
            })?,
        )?;
        let (may, own, clock) = (m.permissions.clone(), dir.to_owned(), self.clock.clone());
        y.set(
            "write",
            lua.create_function(move |_, (name, text): (String, mlua::LuaString)| {
                clock
                    .outside(|| {
                        let at = allowed_file(&may, &own, &name)?;
                        std::fs::write(at, text.as_bytes()).map_err(|e| e.to_string())
                    })
                    .or_else(no)
            })?,
        )
    }

    /// Calls into Lua with a new clock.
    fn call<T>(&self, work: impl FnOnce(&Lua) -> Got<T>) -> Result<T, String> {
        self.clock.until.set(Instant::now() + MOST_TIME);
        self.clock.late.set(false);
        let c = self.clock.clone();
        self.lua
            .set_hook(
                HookTriggers::new().every_nth_instruction(1_000),
                move |_, _| {
                    if c.late.get() || Instant::now() > c.until.get() {
                        c.late.set(true);
                        return no("It took longer than 50 milliseconds.");
                    }
                    Ok(VmState::Continue)
                },
            )
            .map_err(|e| short(&e))?;
        work(&self.lua).map_err(|e| {
            if self.clock.late.get() {
                "It took longer than 50 milliseconds.".to_owned()
            } else {
                short(&e)
            }
        })
    }

    /// Whether the plugin must end after an error.
    fn fatal(&self, why: &str) -> bool {
        self.clock.late.get() || why.starts_with("It used more")
    }

    /// Does what is asked until nobody can ask any more. Gives why it had to stop before that.
    fn live(&self, asks: &mpsc::Receiver<Ask>) -> Option<String> {
        loop {
            let next = self.timers.borrow().iter().map(|t| t.next).min();
            let ask = match next {
                Some(at) => asks.recv_timeout(at.saturating_duration_since(Instant::now())),
                None => asks
                    .recv()
                    .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
            };
            let got = match ask {
                Ok(Ask::Step(id, args, answer)) => {
                    let f = self.steps.borrow().get(&id).cloned();
                    let got = match f {
                        Some(f) => self.call(|lua| f.call::<()>(lua.to_value(&json!(args))?)),
                        None => Err(format!("Its Lua file does nothing for {id}.")),
                    };
                    let _ = answer.send(got.clone());
                    got
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let now = Instant::now();
                    let due: Vec<Function> = self
                        .timers
                        .borrow_mut()
                        .iter_mut()
                        .filter(|t| t.next <= now)
                        .map(|t| {
                            t.next = now + t.every;
                            t.f.clone()
                        })
                        .collect();
                    due.iter().try_for_each(|f| self.call(|_| f.call::<()>(())))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            };
            if let Err(e) = got {
                if self.fatal(&e) {
                    return Some(e);
                }
                log::info!("plugin: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_have_names() {
        assert_eq!(key_codes("Ctrl+Shift+M"), Some(vec![224, 225, 16]));
        assert_eq!(key_codes("f12"), Some(vec![69]));
        assert_eq!(key_codes("0"), Some(vec![39]));
        assert_eq!(key_codes("magic"), None);
        assert_eq!(key_codes("f99"), None);
    }

    #[test]
    fn only_allowed_addresses_are_reached() {
        let home = ["home".to_owned()];
        let (at, host) = reach(&home, "http://192.168.1.40/cm?a=b").unwrap();
        assert_eq!(at, "http://192.168.1.40:80/cm?a=b");
        assert_eq!(host.as_deref(), Some("192.168.1.40"));
        assert!(reach(&home, "http://8.8.8.8/").is_err());
        assert!(reach(&home, "http://127.0.0.1/").is_err());
        assert!(reach(&home, "http://localhost/").is_err());
        assert!(reach(&home, "http://192.168.1.4@8.8.8.8/").is_err());
        assert!(reach(&home, "file:///etc/passwd").is_err());
        assert!(reach(&[], "http://192.168.1.40/").is_err());
        let one = ["network:api.example.com".to_owned()];
        assert!(reach(&one, "https://api.example.com/x").is_ok());
        assert!(reach(&one, "https://example.com/x").is_err());
    }
}

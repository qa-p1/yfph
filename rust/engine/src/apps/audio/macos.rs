//! Core Audio of macOS. It has no volume for single apps.

use std::ffi::c_void;
use std::ptr::null;

use super::{tool, AppVolume, Got, Output};

type Id = u32;

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyDataSize(
        id: Id,
        a: *const Address,
        qs: u32,
        q: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        id: Id,
        a: *const Address,
        qs: u32,
        q: *const c_void,
        size: *mut u32,
        out: *mut c_void,
    ) -> i32;
    fn AudioObjectSetPropertyData(
        id: Id,
        a: *const Address,
        qs: u32,
        q: *const c_void,
        size: u32,
        v: *const c_void,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFStringGetCString(s: *const c_void, buf: *mut u8, len: isize, encoding: u32) -> u8;
    fn CFRelease(s: *const c_void);
}

const SYSTEM: Id = 1;
const fn code(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}
const GLOBAL: u32 = code(b"glob");
const OUT: u32 = code(b"outp");
const IN: u32 = code(b"inpt");
const DEVICES: u32 = code(b"dev#");
const DEFAULT_OUT: u32 = code(b"dOut");
const DEFAULT_IN: u32 = code(b"dIn ");
const NAME: u32 = code(b"lnam");
const STREAMS: u32 = code(b"stm#");
const MUTE: u32 = code(b"mute");
const RUNS: u32 = code(b"gone");

fn at(selector: u32, scope: u32) -> Address {
    Address {
        selector,
        scope,
        element: 0,
    }
}

fn get<T: Default>(id: Id, a: &Address) -> Option<T> {
    let mut v = T::default();
    let mut size = size_of::<T>() as u32;
    // SAFETY: `v` has room for `size` bytes; T is a number or a pointer-sized integer.
    let ok = unsafe {
        AudioObjectGetPropertyData(id, a, 0, null(), &mut size, (&raw mut v).cast::<c_void>())
    };
    (ok == 0).then_some(v)
}

fn set(id: Id, a: &Address, v: u32) -> bool {
    // SAFETY: the value is four bytes, as every property set here wants.
    unsafe { AudioObjectSetPropertyData(id, a, 0, null(), 4, (&raw const v).cast::<c_void>()) == 0 }
}

fn size(id: Id, a: &Address) -> u32 {
    let mut n = 0;
    // SAFETY: only writes the size.
    unsafe { AudioObjectGetPropertyDataSize(id, a, 0, null(), &mut n) };
    n
}

fn devices(scope: u32) -> Vec<Id> {
    let a = at(DEVICES, GLOBAL);
    let mut bytes = size(SYSTEM, &a);
    let mut ids = vec![0 as Id; bytes as usize / 4];
    // SAFETY: `ids` holds `bytes` bytes.
    unsafe {
        AudioObjectGetPropertyData(SYSTEM, &a, 0, null(), &mut bytes, ids.as_mut_ptr().cast())
    };
    ids.retain(|&d| size(d, &at(STREAMS, scope)) > 0);
    ids
}

fn name(id: Id) -> String {
    let Some(s) = get::<usize>(id, &at(NAME, GLOBAL)).filter(|&s| s != 0) else {
        return String::new();
    };
    let s = s as *const c_void;
    let mut buf = [0u8; 256];
    // SAFETY: `s` is a string that is ours to release; the buffer length matches.
    unsafe {
        CFStringGetCString(s, buf.as_mut_ptr(), buf.len() as isize, 0x0800_0100);
        CFRelease(s);
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(0);
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

fn is_cable(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("blackhole") || n.contains("yfph")
}

pub fn volume() -> Got<(f32, bool)> {
    let raw = tool("osascript", &["-e", "get volume settings"])?;
    parse(&raw).ok_or_else(|| "These speakers have no volume of their own.".to_owned())
}

fn parse(raw: &str) -> Option<(f32, bool)> {
    let field = |k: &str| {
        raw.split(',')
            .find_map(|p| p.trim().strip_prefix(k))
            .map(str::trim)
    };
    let v: f32 = field("output volume:")?.parse().ok()?;
    Some((v / 100.0, field("output muted:") == Some("true")))
}

pub fn set_volume(v: f32) -> Got<()> {
    let script = format!(
        "set volume output volume {} without output muted",
        (v * 100.0).round()
    );
    tool("osascript", &["-e", &script]).map(|_| ())
}

pub fn set_muted(m: bool) -> Got<()> {
    tool(
        "osascript",
        &["-e", &format!("set volume output muted {m}")],
    )
    .map(|_| ())
}

pub fn outputs() -> Got<Vec<Output>> {
    let now = get::<Id>(SYSTEM, &at(DEFAULT_OUT, GLOBAL));
    Ok(devices(OUT)
        .into_iter()
        .map(|d| Output {
            id: d.to_string(),
            name: name(d),
            on: Some(d) == now,
        })
        .filter(|o| !is_cable(&o.name))
        .collect())
}

pub fn use_output(id: &str) -> Got<()> {
    id.parse()
        .ok()
        .filter(|&d| set(SYSTEM, &at(DEFAULT_OUT, GLOBAL), d))
        .map(|_| ())
        .ok_or_else(|| "Those speakers are gone.".to_owned())
}

fn own_mic() -> Option<Id> {
    let now = get::<Id>(SYSTEM, &at(DEFAULT_IN, GLOBAL));
    let mut all = devices(IN);
    all.retain(|&d| !is_cable(&name(d)));
    all.sort_by_key(|&d| Some(d) != now);
    all.first().copied()
}

/// Something listens to a real microphone of this Mac. A cable is left out, because yfph itself
/// keeps it running.
pub fn mic_runs() -> bool {
    let mut all = devices(IN);
    all.retain(|&d| !is_cable(&name(d)));
    all.iter()
        .any(|&d| get::<u32>(d, &at(RUNS, GLOBAL)).is_some_and(|v| v != 0))
}

pub fn mic_muted() -> Got<Option<bool>> {
    Ok(own_mic().and_then(|d| get::<u32>(d, &at(MUTE, IN)).map(|v| v != 0)))
}

pub fn set_mic_muted(m: bool) -> Got<()> {
    let mic = own_mic().ok_or("This computer has no microphone of its own.")?;
    set(mic, &at(MUTE, IN), u32::from(m))
        .then_some(())
        .ok_or_else(|| "This microphone cannot be muted by an app.".to_owned())
}

pub fn apps() -> Got<Vec<AppVolume>> {
    Err("macOS only has one volume for everything.".to_owned())
}

pub fn set_app(_: &str, _: f32, _: bool) -> Got<()> {
    Err("macOS only has one volume for everything.".to_owned())
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_what_the_mac_says() {
        let raw = "output volume:44, input volume:75, alert volume:100, output muted:true";
        assert_eq!(super::parse(raw), Some((0.44, true)));
        assert_eq!(super::parse("output volume:missing value"), None);
    }
}

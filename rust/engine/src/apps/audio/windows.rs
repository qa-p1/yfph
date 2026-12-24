//! Core Audio of Windows.

use std::path::Path;

use windows::core::{interface, IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, EDataFlow, ERole,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

use super::{AppVolume, Got, Output};

/// The interface behind "set as default" in the sound settings. Windows has no public one.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn a(&self) -> HRESULT;
    unsafe fn b(&self) -> HRESULT;
    unsafe fn c(&self) -> HRESULT;
    unsafe fn d(&self) -> HRESULT;
    unsafe fn e(&self) -> HRESULT;
    unsafe fn f(&self) -> HRESULT;
    unsafe fn g(&self) -> HRESULT;
    unsafe fn h(&self) -> HRESULT;
    unsafe fn i(&self) -> HRESULT;
    unsafe fn j(&self) -> HRESULT;
    unsafe fn set_default(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

fn plain(e: windows::core::Error) -> String {
    log::debug!("windows sound: {e}");
    "Windows did not let yfph change the sound.".to_owned()
}

fn all_devices() -> Got<IMMDeviceEnumerator> {
    // SAFETY: standard COM start on this thread; calling it twice is allowed.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(plain)
    }
}

/// Takes a string that Windows allocated.
fn take(s: PWSTR) -> String {
    // SAFETY: `s` is null or a string from CoTaskMemAlloc that nobody else frees.
    unsafe {
        let got = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as *const _));
        got
    }
}

fn id_of(d: &IMMDevice) -> String {
    // SAFETY: plain COM call; the string is freed in `take`.
    unsafe { d.GetId() }.map(take).unwrap_or_default()
}

fn name_of(d: &IMMDevice) -> String {
    // SAFETY: plain COM calls on a live device.
    unsafe {
        d.OpenPropertyStore(STGM_READ)
            .and_then(|s| s.GetValue(&PKEY_Device_FriendlyName))
            .map(|v| v.to_string())
            .unwrap_or_default()
    }
}

fn level(flow: EDataFlow) -> Got<IAudioEndpointVolume> {
    // SAFETY: plain COM calls.
    unsafe {
        let d = all_devices()?
            .GetDefaultAudioEndpoint(flow, eConsole)
            .map_err(|_| "This computer has no speakers.".to_owned())?;
        d.Activate(CLSCTX_ALL, None).map_err(plain)
    }
}

pub fn volume() -> Got<(f32, bool)> {
    let l = level(eRender)?;
    // SAFETY: plain COM calls.
    unsafe {
        Ok((
            l.GetMasterVolumeLevelScalar().map_err(plain)?,
            l.GetMute().map_err(plain)?.as_bool(),
        ))
    }
}

pub fn set_volume(v: f32) -> Got<()> {
    let l = level(eRender)?;
    // SAFETY: plain COM calls.
    unsafe {
        l.SetMasterVolumeLevelScalar(v, std::ptr::null())
            .map_err(plain)?;
        if v > 0.0 {
            l.SetMute(false, std::ptr::null()).map_err(plain)?;
        }
    }
    Ok(())
}

pub fn set_muted(m: bool) -> Got<()> {
    // SAFETY: plain COM call.
    unsafe { level(eRender)?.SetMute(m, std::ptr::null()).map_err(plain) }
}

fn devices(flow: EDataFlow) -> Got<Vec<IMMDevice>> {
    // SAFETY: plain COM calls.
    unsafe {
        let all = all_devices()?
            .EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)
            .map_err(plain)?;
        Ok((0..all.GetCount().unwrap_or(0))
            .filter_map(|i| all.Item(i).ok())
            .collect())
    }
}

/// The cable that carries yfph's microphone is not something to listen through.
fn is_cable(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("vb-audio") || n.contains("cable") || n.contains("yfph")
}

pub fn outputs() -> Got<Vec<Output>> {
    // SAFETY: plain COM calls.
    let now = unsafe { all_devices()?.GetDefaultAudioEndpoint(eRender, eConsole) }
        .map(|d| id_of(&d))
        .unwrap_or_default();
    Ok(devices(eRender)?
        .iter()
        .map(|d| Output {
            id: id_of(d),
            name: name_of(d),
            on: id_of(d) == now,
        })
        .filter(|o| !is_cable(&o.name))
        .collect())
}

pub fn use_output(id: &str) -> Got<()> {
    if !outputs()?.iter().any(|o| o.id == id) {
        return Err("Those speakers are gone.".to_owned());
    }
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    // SAFETY: the class and its method order are the same since Windows 7; `wide` ends in zero.
    unsafe {
        let p: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL).map_err(plain)?;
        for role in [eConsole, eMultimedia, eCommunications] {
            p.set_default(PCWSTR(wide.as_ptr()), role)
                .ok()
                .map_err(plain)?;
        }
    }
    Ok(())
}

fn own_mic() -> Got<Option<IAudioEndpointVolume>> {
    // SAFETY: plain COM calls.
    let now = unsafe { all_devices()?.GetDefaultAudioEndpoint(eCapture, eConsole) }
        .map(|d| id_of(&d))
        .unwrap_or_default();
    let mut all: Vec<IMMDevice> = devices(eCapture)?
        .into_iter()
        .filter(|d| !is_cable(&name_of(d)))
        .collect();
    all.sort_by_key(|d| id_of(d) != now);
    match all.first() {
        // SAFETY: plain COM call.
        Some(d) => unsafe { d.Activate(CLSCTX_ALL, None) }
            .map(Some)
            .map_err(plain),
        None => Ok(None),
    }
}

pub fn mic_muted() -> Got<Option<bool>> {
    match own_mic()? {
        // SAFETY: plain COM call.
        Some(m) => Ok(Some(unsafe { m.GetMute() }.map_err(plain)?.as_bool())),
        None => Ok(None),
    }
}

pub fn set_mic_muted(muted: bool) -> Got<()> {
    let m = own_mic()?.ok_or("This computer has no microphone of its own.")?;
    // SAFETY: plain COM call.
    unsafe { m.SetMute(muted, std::ptr::null()).map_err(plain) }
}

fn program(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed below; the buffer and its length match.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let got =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        got.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(Path::new(&path).file_stem()?.to_string_lossy().into_owned())
    }
}

/// Every session with its app: sessions of all speakers, since an app may use its own.
fn sessions() -> Got<Vec<(String, ISimpleAudioVolume)>> {
    let mut out = Vec::new();
    for d in devices(eRender)? {
        // SAFETY: plain COM calls.
        unsafe {
            let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(all) = m.GetSessionEnumerator() else {
                continue;
            };
            for i in 0..all.GetCount().unwrap_or(0) {
                let Ok(c) = all
                    .GetSession(i)
                    .and_then(|s| s.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                let name = if c.IsSystemSoundsSession().0 == 0 {
                    Some("System sounds".to_owned())
                } else {
                    c.GetProcessId().ok().and_then(program)
                };
                if let (Some(name), Ok(v)) = (name, c.cast::<ISimpleAudioVolume>()) {
                    if !name.to_lowercase().starts_with("yfph") {
                        out.push((name, v));
                    }
                }
            }
        }
    }
    Ok(out)
}

pub fn apps() -> Got<Vec<AppVolume>> {
    let mut out: Vec<AppVolume> = Vec::new();
    for (name, v) in sessions()? {
        // SAFETY: plain COM calls.
        let (volume, muted) = unsafe {
            (
                v.GetMasterVolume().unwrap_or(1.0),
                v.GetMute().is_ok_and(|m| m.as_bool()),
            )
        };
        let id = name.to_lowercase();
        match out.iter_mut().find(|a| a.id == id) {
            Some(a) => {
                a.volume = a.volume.max(volume);
                a.muted &= muted;
            }
            None => out.push(AppVolume {
                name: crate::apps::privacy::nice(&name),
                id,
                volume,
                muted,
            }),
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

pub fn set_app(id: &str, volume: f32, muted: bool) -> Got<()> {
    let mut any = false;
    for (name, v) in sessions()? {
        if name.to_lowercase() == id {
            // SAFETY: plain COM calls.
            unsafe {
                v.SetMasterVolume(volume, std::ptr::null()).map_err(plain)?;
                v.SetMute(muted, std::ptr::null()).map_err(plain)?;
            }
            any = true;
        }
    }
    any.then_some(())
        .ok_or_else(|| "That app stopped playing.".to_owned())
}

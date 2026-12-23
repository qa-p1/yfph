//! The camera other apps see on Windows. The library in `native/windows/vcam` is loaded by Windows
//! (11) or by the apps themselves (10), and reads the pictures from our pipe.

use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use windows::core::{s, w, Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_PIPE_CONNECTED, HANDLE,
    HLOCAL, INVALID_HANDLE_VALUE,
};
use windows::Win32::Media::MediaFoundation::{
    IMFVirtualCamera, MFShutdown, MFStartup, MFSTARTUP_FULL, MF_VERSION,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

use super::{check_size, pack, VCam, VCamError};
use crate::media::rtc::I420View;

/// The camera of Windows 11, as in `common.h`.
pub const CLASS: &str = "{8E42B91F-6B2C-4E7A-9F14-7D8E12C4A501}";
/// The camera of Windows 10.
pub const CLASS_10: &str = "{9F51C20A-7C3D-4F8B-8A25-3E9F21D5B602}";
const PIPE: PCWSTR = w!(r"\\.\pipe\yfph-cam");
const MARK: u32 = 0x4850_4659;
/// The person at this computer and the camera service may read, nobody else.
const WHO: PCWSTR = w!("D:(A;;GA;;;SY)(A;;GA;;;OW)(A;;GR;;;LS)(A;;GR;;;IU)");

/// The newest picture with its head, and its number.
#[derive(Default)]
struct Shared {
    now: Mutex<(u64, Arc<Vec<u8>>)>,
    fresh: Condvar,
    end: AtomicBool,
    watching: AtomicUsize,
}

pub struct WindowsVCam {
    size: (u32, u32),
    shared: Arc<Shared>,
}

impl WindowsVCam {
    pub fn open(size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        if !registered() {
            return Err(VCamError::NeedsSetup("Set up yfph Camera once.".to_owned()));
        }
        show_camera(true)?;
        Self::serve(size)
    }

    /// Opens the pipe alone, which is what tests need.
    pub fn serve(size: (u32, u32)) -> Result<Self, VCamError> {
        let first = door(true)?;
        let shared = Arc::new(Shared::default());
        let me = Arc::clone(&shared);
        let first = first.0 as usize;
        std::thread::Builder::new()
            .name("camera pipe".to_owned())
            .spawn(move || listen(&me, HANDLE(first as *mut c_void)))
            .map_err(|e| VCamError::Io(e.to_string()))?;
        Ok(Self { size, shared })
    }
}

/// One place for a reader to come in.
fn door(first: bool) -> Result<HANDLE, VCamError> {
    let mut who = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the text is a constant, and what it makes is freed below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(WHO, SDDL_REVISION_1, &mut who, None)
            .map_err(|e| VCamError::Io(e.to_string()))?;
        let rules = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: who.0,
            bInheritHandle: false.into(),
        };
        let mut open = PIPE_ACCESS_OUTBOUND;
        if first {
            open |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        let pipe = CreateNamedPipeW(
            PIPE,
            open,
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            1 << 22,
            0,
            0,
            Some(&rules),
        );
        let failed = GetLastError();
        let _ = LocalFree(Some(HLOCAL(who.0)));
        if pipe != INVALID_HANDLE_VALUE {
            return Ok(pipe);
        }
        Err(VCamError::Io(if failed == ERROR_ACCESS_DENIED {
            "Another yfph already runs the camera.".to_owned()
        } else {
            format!("camera pipe: {failed:?}")
        }))
    }
}

/// Lets readers in, each with a thread of its own, so that a slow one holds up nobody.
fn listen(me: &Arc<Shared>, first: HANDLE) {
    let mut pipe = first;
    loop {
        // SAFETY: `pipe` is ours and open.
        let came = unsafe {
            ConnectNamedPipe(pipe, None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED
        };
        if me.end.load(Ordering::Relaxed) || !came {
            // SAFETY: nobody else has this handle.
            let _ = unsafe { CloseHandle(pipe) };
            if me.end.load(Ordering::Relaxed) {
                return;
            }
        } else {
            // SAFETY: the file is the only owner from here on.
            let to = unsafe { File::from_raw_handle(pipe.0) };
            let me = Arc::clone(me);
            std::thread::spawn(move || {
                me.watching.fetch_add(1, Ordering::Relaxed);
                send(&me, to);
                me.watching.fetch_sub(1, Ordering::Relaxed);
            });
        }
        pipe = loop {
            match door(false) {
                Ok(p) => break p,
                Err(e) => {
                    log::warn!("{e}");
                    std::thread::sleep(Duration::from_secs(1));
                    if me.end.load(Ordering::Relaxed) {
                        return;
                    }
                }
            }
        };
    }
}

fn send(me: &Shared, mut to: File) {
    let mut seen = 0;
    while !me.end.load(Ordering::Relaxed) {
        let picture = {
            let g = me.now.lock().unwrap_or_else(PoisonError::into_inner);
            let (g, _) = me
                .fresh
                .wait_timeout_while(g, Duration::from_millis(500), |n| n.0 == seen)
                .unwrap_or_else(PoisonError::into_inner);
            if g.0 == seen {
                continue;
            }
            seen = g.0;
            Arc::clone(&g.1)
        };
        if to.write_all(&picture).is_err() {
            return;
        }
    }
}

impl VCam for WindowsVCam {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError> {
        check_size(self.size, p)?;
        if self.shared.watching.load(Ordering::Relaxed) == 0 {
            return Ok(());
        }
        let mut all = Vec::with_capacity(16 + (p.width * p.height * 3 / 2) as usize);
        all.resize(16, 0);
        pack(p, &mut all);
        let bytes = (all.len() - 16) as u32;
        for (n, v) in [MARK, p.width, p.height, bytes].iter().enumerate() {
            all[n * 4..n * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        let mut now = self
            .shared
            .now
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *now = (now.0 + 1, Arc::new(all));
        drop(now);
        self.shared.fresh.notify_all();
        Ok(())
    }

    fn used_by(&self) -> Option<String> {
        (self.shared.watching.load(Ordering::Relaxed) > 0)
            .then(|| crate::apps::privacy::app_using("webcam").unwrap_or("An app".to_owned()))
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

impl Drop for WindowsVCam {
    fn drop(&mut self) {
        self.shared.end.store(true, Ordering::Relaxed);
        self.shared.fresh.notify_all();
        // Someone has to come in, or the listener would wait for the next reader.
        let _ = File::open(r"\\.\pipe\yfph-cam");
    }
}

/// Whether setup has told Windows about the camera.
pub fn registered() -> bool {
    [CLASS, CLASS_10].iter().any(|c| part_of(c).is_some())
}

/// The library that Windows loads for a camera.
pub fn part_of(class: &str) -> Option<std::path::PathBuf> {
    use windows::core::HSTRING;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let key = HSTRING::from(format!(r"SOFTWARE\Classes\CLSID\{class}\InprocServer32"));
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the buffer has the size that is passed along.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &key,
            None,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let n = text.iter().position(|c| *c == 0)?;
    let at = std::path::PathBuf::from(String::from_utf16_lossy(&text[..n]));
    (r.is_ok() && at.is_file()).then_some(at)
}

type Create = unsafe extern "system" fn(
    kind: i32,
    lifetime: i32,
    access: i32,
    name: PCWSTR,
    class: PCWSTR,
    categories: *const GUID,
    count: u32,
    out: *mut *mut c_void,
) -> HRESULT;

/// Puts the camera into the list of Windows 11, or takes it out. It stays there after yfph closes,
/// so that apps remember it. Windows 10 lists it by itself.
pub fn show_camera(on: bool) -> Result<(), VCamError> {
    let work = move || -> windows::core::Result<()> {
        // SAFETY: the function has this signature since Windows 11, and older systems lack it.
        // Everything made here ends here.
        unsafe {
            let Ok(lib) = LoadLibraryW(w!("mfsensorgroup.dll")) else {
                return Ok(());
            };
            let Some(f) = GetProcAddress(lib, s!("MFCreateVirtualCamera")) else {
                return Ok(());
            };
            let create: Create = std::mem::transmute(f);
            let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
            let class: Vec<u16> = CLASS.encode_utf16().chain([0]).collect();
            let mut made = std::ptr::null_mut();
            // A software camera that stays, for this person.
            let r = create(
                0,
                1,
                0,
                w!("yfph Camera"),
                PCWSTR(class.as_ptr()),
                std::ptr::null(),
                0,
                &mut made,
            )
            .and_then(|| {
                let cam = IMFVirtualCamera::from_raw(made);
                if on {
                    cam.Start(None)
                } else {
                    cam.Remove()
                }
            });
            let _ = MFShutdown();
            if com {
                CoUninitialize();
            }
            r
        }
    };
    // Windows wants this on a thread without a window.
    let done = std::thread::spawn(work).join();
    match done {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => {
            log::warn!("MFCreateVirtualCamera: {e}");
            Err(VCamError::NeedsSetup(
                "Windows did not start the camera. Set it up again.".to_owned(),
            ))
        }
        Err(_) => Err(VCamError::Io("the camera thread ended".to_owned())),
    }
}

//! Windows Graphics Capture for screens and windows, and the older screen copy where it is missing.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use windows::core::{Interface, BOOL, PCWSTR, PWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::POINTL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::{
    BitBlt, ChangeDisplaySettingsExW, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject,
    EnumDisplayDevicesW, EnumDisplayMonitors, EnumDisplaySettingsW, GdiFlush, GetDC,
    GetMonitorInfoW, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT,
    CDS_UPDATEREGISTRY, DEVMODEW, DIB_RGB_COLORS, DISPLAY_DEVICEW, DM_PELSHEIGHT, DM_PELSWIDTH,
    DM_POSITION, ENUM_DISPLAY_SETTINGS_MODE, HBITMAP, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    SRCCOPY,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::WinRT::Direct3D11::{
    CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess,
};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, EnumWindows, GetCursorInfo, GetIconInfo, GetWindowLongW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, SetWindowPos,
    ShowWindow, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, GWL_EXSTYLE, ICONINFO, MONITORINFOF_PRIMARY,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWNOACTIVATE, WS_EX_TOOLWINDOW,
};

use super::{AppWindow, Bgra, Display, Grab, ScreenError, ScreenSource};

fn failed(e: windows::core::Error) -> ScreenError {
    ScreenError::Failed(e.to_string())
}

fn wide(s: &[u16]) -> String {
    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..end])
}

fn monitors() -> Vec<(HMONITOR, MONITORINFOEXW)> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, to: LPARAM) -> BOOL {
        // SAFETY: `to` is the list passed below, which outlives the call.
        unsafe { &mut *(to.0 as *mut Vec<HMONITOR>) }.push(m);
        BOOL(1)
    }
    let mut all: Vec<HMONITOR> = Vec::new();
    // SAFETY: `each` gets a pointer to `all`, which lives until the call returns.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut all as isize)) };
    all.into_iter()
        .filter_map(|m| {
            let mut i = MONITORINFOEXW::default();
            i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            // SAFETY: the size says that the longer structure is behind the pointer.
            unsafe { GetMonitorInfoW(m, (&raw mut i).cast::<MONITORINFO>()) }
                .as_bool()
                .then_some((m, i))
        })
        .collect()
}

pub fn displays() -> Vec<Display> {
    monitors()
        .iter()
        .enumerate()
        .map(|(n, (_, i))| {
            let r = i.monitorInfo.rcMonitor;
            let mut d = DISPLAY_DEVICEW {
                cb: size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            // SAFETY: the name ends with a zero and `d` knows its own size.
            let known =
                unsafe { EnumDisplayDevicesW(PCWSTR(i.szDevice.as_ptr()), 0, &mut d, 0) }.as_bool();
            let name = if known {
                wide(&d.DeviceString)
            } else {
                String::new()
            };
            Display {
                id: wide(&i.szDevice),
                name: if name.is_empty() || name.starts_with("Generic") {
                    format!("Screen {}", n + 1)
                } else {
                    name
                },
                x: r.left,
                y: r.top,
                width: (r.right - r.left).max(0) as u32,
                height: (r.bottom - r.top).max(0) as u32,
                main: i.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            }
        })
        .collect()
}

/// Gives a screen the closest size that it can have.
pub fn set_size(id: &str, width: u32, height: u32) {
    let name: Vec<u16> = id.encode_utf16().chain([0]).collect();
    let mut best: Option<(u32, DEVMODEW)> = None;
    for n in 0.. {
        let mut m = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        // SAFETY: `name` ends with a zero and `m` knows its own size.
        let more = unsafe {
            EnumDisplaySettingsW(PCWSTR(name.as_ptr()), ENUM_DISPLAY_SETTINGS_MODE(n), &mut m)
        };
        if !more.as_bool() {
            break;
        }
        let off = m.dmPelsWidth.abs_diff(width) + m.dmPelsHeight.abs_diff(height);
        if best.as_ref().is_none_or(|b| off < b.0) {
            best = Some((off, m));
        }
    }
    if let Some((_, mut m)) = best {
        m.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT;
        // SAFETY: `m` is a mode that Windows listed for this screen.
        unsafe {
            ChangeDisplaySettingsExW(
                PCWSTR(name.as_ptr()),
                Some(&m),
                None,
                CDS_UPDATEREGISTRY,
                None,
            )
        };
    }
}

/// Moves a screen on the desktop. Windows closes gaps by itself.
pub fn set_place(id: &str, x: i32, y: i32) {
    let name: Vec<u16> = id.encode_utf16().chain([0]).collect();
    let mut m = DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        dmFields: DM_POSITION,
        ..Default::default()
    };
    m.Anonymous1.Anonymous2.dmPosition = POINTL { x, y };
    // SAFETY: only the position is marked as set, and it is.
    unsafe {
        ChangeDisplaySettingsExW(
            PCWSTR(name.as_ptr()),
            Some(&m),
            None,
            CDS_UPDATEREGISTRY,
            None,
        )
    };
}

fn frame_of(w: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: `r` is as big as said.
    unsafe {
        DwmGetWindowAttribute(
            w,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut r).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    Some(r)
}

fn program_of(w: HWND) -> String {
    let mut pid = 0;
    let mut path = [0u16; 512];
    let mut n = path.len() as u32;
    // SAFETY: the buffers are as long as said and the handle is closed by `Owned`.
    unsafe {
        GetWindowThreadProcessId(w, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let p = windows::core::Owned::new(p);
        if QueryFullProcessImageNameW(*p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n)
            .is_err()
        {
            return String::new();
        }
    }
    let path = String::from_utf16_lossy(&path[..n as usize]);
    path.rsplit('\\')
        .next()
        .unwrap_or_default()
        .trim_end_matches(".exe")
        .to_owned()
}

pub fn windows() -> Vec<AppWindow> {
    unsafe extern "system" fn each(w: HWND, to: LPARAM) -> BOOL {
        // SAFETY: `to` is the list passed below, which outlives the call.
        unsafe { &mut *(to.0 as *mut Vec<HWND>) }.push(w);
        BOOL(1)
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: `each` gets a pointer to `all`, which lives until the call returns.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    all.into_iter()
        .filter_map(|w| {
            let mut hidden = 0u32;
            // SAFETY: only questions about a window; the buffers are as long as said.
            unsafe {
                if !IsWindowVisible(w).as_bool()
                    || IsIconic(w).as_bool()
                    || GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
                {
                    return None;
                }
                let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&raw mut hidden).cast(), 4);
            }
            let mut title = [0u16; 256];
            // SAFETY: the buffer knows its own length.
            let n = unsafe { GetWindowTextW(w, &mut title) };
            if hidden != 0 || n <= 0 {
                return None;
            }
            let r = frame_of(w)?;
            Some(AppWindow {
                id: (w.0 as isize).to_string(),
                title: String::from_utf16_lossy(&title[..n as usize]),
                app: program_of(w),
                x: r.left,
                y: r.top,
                width: (r.right - r.left).max(0) as u32,
                height: (r.bottom - r.top).max(0) as u32,
            })
        })
        .filter(|w| w.width > 40 && w.height > 40)
        .collect()
}

/// Moves a window and leaves it where it is in the pile.
pub fn move_window(id: &str, x: i32, y: i32, width: u32, height: u32) {
    let Ok(n) = id.parse::<isize>() else { return };
    let w = HWND(n as *mut _);
    // SAFETY: a window that is gone only makes these calls fail.
    unsafe {
        if IsZoomed(w).as_bool() {
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        }
        let _ = SetWindowPos(
            w,
            None,
            x,
            y,
            width as i32,
            height as i32,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

fn find_monitor(id: &str) -> Option<(HMONITOR, RECT)> {
    let all = displays();
    let want = super::pick(&all, id)?.id.clone();
    monitors()
        .into_iter()
        .find(|(_, i)| wide(&i.szDevice) == want)
        .map(|(m, i)| (m, i.monitorInfo.rcMonitor))
}

pub fn open(s: &ScreenSource) -> Result<Box<dyn Grab>, ScreenError> {
    // SAFETY: once for each thread; a second time only says so.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    match s {
        ScreenSource::Window(id) => {
            let w = HWND(id.parse::<isize>().map_err(|_| ScreenError::Gone)? as *mut _);
            // SAFETY: only asks whether the window is there.
            if !unsafe { IsWindow(Some(w)) }.as_bool() {
                return Err(ScreenError::Gone);
            }
            let item = item(|i| {
                // SAFETY: `w` is a window that is there now.
                unsafe { i.CreateForWindow(w) }
            });
            Ok(Box::new(
                Modern::open(item.map_err(failed)?).map_err(failed)?,
            ))
        }
        ScreenSource::Display(id) => {
            let (m, r) = find_monitor(id).ok_or(ScreenError::Gone)?;
            let modern = item(|i| {
                // SAFETY: `m` is a screen that is there now.
                unsafe { i.CreateForMonitor(m) }
            })
            .and_then(Modern::open);
            match modern {
                Ok(g) => Ok(Box::new(g)),
                Err(e) => {
                    log::warn!("the newer screen capture is missing: {e}");
                    Ok(Box::new(Copy::open(id.clone(), r)?))
                }
            }
        }
    }
}

fn item(
    make: impl FnOnce(&IGraphicsCaptureItemInterop) -> windows::core::Result<GraphicsCaptureItem>,
) -> windows::core::Result<GraphicsCaptureItem> {
    let i = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    make(&i)
}

enum Said {
    Picture,
    Gone,
}

struct Modern {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    winrt: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    said: Receiver<Said>,
    size: SizeInt32,
    copy: Option<(ID3D11Texture2D, u32, u32)>,
    first: bool,
}

const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

impl Modern {
    fn open(item: GraphicsCaptureItem) -> windows::core::Result<Self> {
        let (mut device, mut context) = (None, None);
        for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            // SAFETY: the two results are options that Windows fills.
            let r = unsafe {
                D3D11CreateDevice(
                    None,
                    kind,
                    Default::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            };
            if r.is_ok() {
                break;
            }
        }
        let none = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
        let device: ID3D11Device = device.ok_or_else(none)?;
        let context = context.ok_or_else(none)?;
        // SAFETY: the device was made just now.
        let winrt: IDirect3DDevice =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? }
                .cast()?;
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, FORMAT, 2, size)?;
        let (tx, said) = std::sync::mpsc::channel();
        let gone = tx.clone();
        pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Said::Picture);
            Ok(())
        }))?;
        item.Closed(&TypedEventHandler::new(move |_, _| {
            let _ = gone.send(Said::Gone);
            Ok(())
        }))?;
        let session = pool.CreateCaptureSession(&item)?;
        // Only newer versions of Windows can hide the yellow frame.
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        Ok(Self {
            device,
            context,
            winrt,
            pool,
            session,
            said,
            size,
            copy: None,
            first: true,
        })
    }

    fn read(&mut self, take: &mut dyn FnMut(Bgra<'_>)) -> windows::core::Result<bool> {
        // Only the newest one counts.
        let mut frame = None;
        while let Ok(f) = self.pool.TryGetNextFrame() {
            frame = Some(f);
        }
        let Some(frame) = frame else { return Ok(false) };
        let size = frame.ContentSize()?;
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the surface of a frame is always a texture.
        let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
        let mut d = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: only fills `d`.
        unsafe { texture.GetDesc(&mut d) };
        if self
            .copy
            .as_ref()
            .is_none_or(|(_, w, h)| (*w, *h) != (d.Width, d.Height))
        {
            let want = D3D11_TEXTURE2D_DESC {
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                ..d
            };
            let mut t = None;
            // SAFETY: `want` is complete and `t` is filled by the call.
            unsafe { self.device.CreateTexture2D(&want, None, Some(&mut t))? };
            self.copy = t.map(|t| (t, d.Width, d.Height));
        }
        let Some((copy, w, h)) = &self.copy else {
            return Ok(false);
        };
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: both textures have the same size; the memory is used only until `Unmap`.
        unsafe {
            self.context.CopyResource(copy, &texture);
            self.context
                .Map(copy, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let stride = map.RowPitch as usize;
            take(Bgra {
                width: (size.Width.max(0) as usize).min(*w as usize),
                height: (size.Height.max(0) as usize).min(*h as usize),
                stride,
                data: std::slice::from_raw_parts(map.pData.cast(), stride * *h as usize),
            });
            self.context.Unmap(copy, 0);
        }
        drop(frame);
        if (size.Width, size.Height) != (self.size.Width, self.size.Height) {
            self.size = size;
            self.pool.Recreate(&self.winrt, FORMAT, 2, size)?;
        }
        Ok(true)
    }
}

impl Grab for Modern {
    fn next(
        &mut self,
        wait: Duration,
        take: &mut dyn FnMut(Bgra<'_>),
    ) -> Result<bool, ScreenError> {
        let wait = if std::mem::take(&mut self.first) {
            Duration::from_millis(1)
        } else {
            wait
        };
        match self.said.recv_timeout(wait) {
            Ok(Said::Gone) => return Err(ScreenError::Gone),
            Ok(Said::Picture) => {}
            Err(RecvTimeoutError::Timeout) => return Ok(false),
            Err(RecvTimeoutError::Disconnected) => return Err(ScreenError::Gone),
        }
        while let Ok(s) = self.said.try_recv() {
            if matches!(s, Said::Gone) {
                return Err(ScreenError::Gone);
            }
        }
        self.read(take).map_err(failed)
    }
}

impl Drop for Modern {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// Copies the screen as programs always could.
struct Copy {
    id: String,
    at: RECT,
    screen: HDC,
    memory: HDC,
    picture: HBITMAP,
    bits: *mut u8,
    last: u64,
    looked: Instant,
}

impl Copy {
    fn open(id: String, at: RECT) -> Result<Self, ScreenError> {
        let (w, h) = (at.right - at.left, at.bottom - at.top);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                // Below zero means that the first row is the top one.
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: every handle is checked by Windows and freed in `drop`.
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let picture = CreateDIBSection(Some(memory), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(failed)?;
            SelectObject(memory, picture.into());
            Ok(Self {
                id,
                at,
                screen,
                memory,
                picture,
                bits: bits.cast(),
                last: 0,
                looked: Instant::now(),
            })
        }
    }

    fn draw_pointer(&self) {
        let mut c = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        let mut i = ICONINFO::default();
        // SAFETY: the structures know their sizes; the two pictures of the icon are ours to free.
        unsafe {
            if GetCursorInfo(&mut c).is_err() || c.flags != CURSOR_SHOWING {
                return;
            }
            if GetIconInfo(c.hCursor.into(), &mut i).is_err() {
                return;
            }
            let _ = DrawIconEx(
                self.memory,
                c.ptScreenPos.x - self.at.left - i.xHotspot as i32,
                c.ptScreenPos.y - self.at.top - i.yHotspot as i32,
                c.hCursor.into(),
                0,
                0,
                0,
                None,
                DI_NORMAL,
            );
            for b in [i.hbmMask, i.hbmColor] {
                if !b.is_invalid() {
                    let _ = DeleteObject(b.into());
                }
            }
        }
    }
}

impl Grab for Copy {
    fn next(
        &mut self,
        wait: Duration,
        take: &mut dyn FnMut(Bgra<'_>),
    ) -> Result<bool, ScreenError> {
        if self.looked.elapsed() > Duration::from_secs(1) {
            self.looked = Instant::now();
            if find_monitor(&self.id).map(|m| m.1) != Some(self.at) {
                return Err(ScreenError::Failed(
                    "the screen changed its size".to_owned(),
                ));
            }
        }
        let (w, h) = (self.at.right - self.at.left, self.at.bottom - self.at.top);
        // SAFETY: both contexts are open and `w` x `h` is the size of our picture.
        unsafe {
            BitBlt(
                self.memory,
                0,
                0,
                w,
                h,
                Some(self.screen),
                self.at.left,
                self.at.top,
                SRCCOPY | CAPTUREBLT,
            )
        }
        .map_err(failed)?;
        self.draw_pointer();
        // SAFETY: makes sure that the drawing is done before the memory is read.
        let _ = unsafe { GdiFlush() };
        // SAFETY: the picture has four bytes for each point and lives as long as `self`.
        let data = unsafe { std::slice::from_raw_parts(self.bits, (w * h) as usize * 4) };
        // Nothing here says when something changed, so a sample of the points is compared.
        let mark = data
            .chunks_exact(8)
            .step_by(7)
            .fold(0xcbf2_9ce4_8422_2325u64, |a, c| {
                let v = c.iter().fold(0u64, |v, b| v << 8 | u64::from(*b));
                (a ^ v).wrapping_mul(0x0100_0000_01b3)
            });
        if mark == self.last {
            std::thread::sleep(wait.min(Duration::from_millis(20)));
            return Ok(false);
        }
        self.last = mark;
        take(Bgra {
            width: w as usize,
            height: h as usize,
            stride: w as usize * 4,
            data,
        });
        Ok(true)
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        // SAFETY: all of these were made in `open` and are not used again.
        unsafe {
            let _ = DeleteDC(self.memory);
            let _ = DeleteObject(self.picture.into());
            ReleaseDC(None, self.screen);
        }
    }
}

//! A layered window above all others, that clicks go through.

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, PeekMessageW, RegisterClassW, SetWindowPos,
    ShowWindow, UpdateLayeredWindowIndirect, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, UPDATELAYEREDWINDOWINFO,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};

use super::paint::{Area, Paint};
use super::{follow_all, Spot};

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: hands on what the system gave.
    unsafe { DefWindowProcW(h, m, w, l) }
}

pub fn run(at: Spot, mut paint: Paint, lines: &Receiver<String>) -> Result<(), String> {
    // SAFETY: all windows and pictures are made and used on this thread, and live until the
    // program ends. The bits of the picture are as many as its size says.
    unsafe { go(at, &mut paint, lines) }.map_err(|e| e.message())
}

unsafe fn go(at: Spot, paint: &mut Paint, lines: &Receiver<String>) -> windows::core::Result<()> {
    let me = GetModuleHandleW(None)?.into();
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: me,
        lpszClassName: w!("yfph_pointer"),
        ..Default::default()
    };
    RegisterClassW(&class);
    let (w, h) = paint.size();
    let win = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class.lpszClassName,
        w!("yfph pointer"),
        WS_POPUP,
        at.x,
        at.y,
        w,
        h,
        None,
        None,
        Some(me),
        None,
    )?;
    let dc = CreateCompatibleDC(None);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            // Less than nothing: the first row is the top one.
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let picture = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
    SelectObject(dc, picture.into());
    let bits = std::slice::from_raw_parts_mut(bits.cast::<u8>(), paint.px.len());
    let mut shown = false;
    let mut raised = Instant::now();
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
        if !follow_all(paint, lines, Duration::from_millis(100)) {
            return Ok(());
        }
        if paint.is_blank() {
            // What is still in the picture must not flash up next time.
            if let Some(a) = paint.render() {
                copy(paint, a, bits);
            }
            if shown {
                let _ = ShowWindow(win, SW_HIDE);
                shown = false;
            }
            continue;
        }
        let part = paint.render();
        if let Some(a) = part {
            copy(paint, a, bits);
        }
        if part.is_some() || !shown {
            let a = part.filter(|_| shown).unwrap_or(Area {
                x0: 0,
                y0: 0,
                x1: w,
                y1: h,
            });
            let dirty = RECT {
                left: a.x0,
                top: a.y0,
                right: a.x1,
                bottom: a.y1,
            };
            let (size, from) = (SIZE { cx: w, cy: h }, POINT::default());
            let place = POINT { x: at.x, y: at.y };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            let news = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                pptDst: &place,
                psize: &size,
                hdcSrc: dc,
                pptSrc: &from,
                crKey: COLORREF(0),
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: &dirty,
                ..Default::default()
            };
            UpdateLayeredWindowIndirect(win, &news).ok()?;
        }
        if !shown {
            let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
        }
        if !shown || raised.elapsed() > Duration::from_secs(1) {
            // Slides in the whole screen are on top too, and the last one wins.
            let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(win, Some(HWND_TOPMOST), 0, 0, 0, 0, keep);
            raised = Instant::now();
        }
        shown = true;
        std::thread::sleep(Duration::from_millis(6));
    }
}

fn copy(p: &Paint, a: Area, to: &mut [u8]) {
    let wide = p.size().0 as usize * 4;
    for y in a.y0 as usize..a.y1 as usize {
        let r = y * wide + a.x0 as usize * 4..y * wide + a.x1 as usize * 4;
        to[r.clone()].copy_from_slice(&p.px[r]);
    }
}

//! Windows 10 DirectShow virtual camera selector (`build < 22000` -> DirectShow softcam filter;
//! `build >= 22000` -> Windows 11 Media Foundation virtual camera) (V3).

pub const WINDOWS_11_FIRST_BUILD: u32 = 22_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowsVCamKind {
    Win11MediaFoundation,
    Win10DirectShow,
}

/// Selects the appropriate Windows virtual camera backend from the OS build number:
/// - Build `>= 22000` (Windows 11, e.g. 22000, 22631, 26100): `MFCreateVirtualCamera` (M4).
/// - Build `< 22000` (Windows 10, e.g. 19045): DirectShow filter `yfph_vcam10.dll` (V3).
pub fn select_windows_vcam_kind(build_number: u32) -> WindowsVCamKind {
    if build_number >= WINDOWS_11_FIRST_BUILD {
        WindowsVCamKind::Win11MediaFoundation
    } else {
        WindowsVCamKind::Win10DirectShow
    }
}

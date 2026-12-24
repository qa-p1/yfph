//! Windows virtual microphone backend targeting VB-CABLE ("CABLE Input") or Virtual Audio Driver (M2/M6).

#[cfg(target_os = "windows")]
use crate::vmic::CpalDeviceSink;
use crate::vmic::{VMic, VMicError};

#[cfg(target_os = "windows")]
pub struct WindowsVMic {
    sink: CpalDeviceSink,
}

#[cfg(target_os = "windows")]
impl WindowsVMic {
    pub fn open() -> Result<Self, VMicError> {
        let sink = CpalDeviceSink::open_matching(
            &["CABLE Input", "Virtual Audio"],
            "Install free VB-CABLE and select 'CABLE Output' as your microphone in other apps.",
        )?;
        Ok(Self { sink })
    }
}

#[cfg(target_os = "windows")]
impl VMic for WindowsVMic {
    fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError> {
        self.sink.push(mono_48k)
    }
}

#[cfg(not(target_os = "windows"))]
pub struct WindowsVMic;

#[cfg(not(target_os = "windows"))]
impl WindowsVMic {
    pub fn open() -> Result<Self, VMicError> {
        Err(VMicError::NotSupported)
    }
}

#[cfg(not(target_os = "windows"))]
impl VMic for WindowsVMic {
    fn push(&mut self, _mono_48k: &[f32]) -> Result<(), VMicError> {
        Err(VMicError::NotSupported)
    }
}

/// Apps that use a microphone now, from the list behind the Windows privacy page.
#[cfg(target_os = "windows")]
pub fn used_by() -> Option<String> {
    crate::apps::privacy::app_using("microphone")
}

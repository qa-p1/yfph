//! macOS virtual microphone backend playing into our MIT HAL plug-in (`yfph.driver` / "yfph Mic") (M2/M6).

#[cfg(target_os = "macos")]
use crate::vmic::CpalDeviceSink;
use crate::vmic::{VMic, VMicError};

#[cfg(target_os = "macos")]
pub struct MacOsVMic {
    sink: CpalDeviceSink,
}

#[cfg(target_os = "macos")]
impl MacOsVMic {
    pub fn open() -> Result<Self, VMicError> {
        let sink = CpalDeviceSink::open_matching(
            &["yfph Mic"],
            "Install /Library/Audio/Plug-Ins/HAL/yfph.driver using Setup to enable yfph Mic.",
        )?;
        Ok(Self { sink })
    }
}

#[cfg(target_os = "macos")]
impl VMic for MacOsVMic {
    fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError> {
        self.sink.push(mono_48k)
    }
}

#[cfg(not(target_os = "macos"))]
pub struct MacOsVMic;

#[cfg(not(target_os = "macos"))]
impl MacOsVMic {
    pub fn open() -> Result<Self, VMicError> {
        Err(VMicError::NotSupported)
    }
}

#[cfg(not(target_os = "macos"))]
impl VMic for MacOsVMic {
    fn push(&mut self, _mono_48k: &[f32]) -> Result<(), VMicError> {
        Err(VMicError::NotSupported)
    }
}

//! The camera other apps see on a Mac: the one of OBS, a free app. macOS only lets signed apps bring
//! a camera of their own, but OBS's takes pictures from any program, also while OBS is closed.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use objc2_core_foundation::{CFDictionary, CFRetained, CFString, CFType};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddressOfPlane,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress,
};

use super::{check_size, VCam, VCamError};
use crate::media::frame::Frame;
use crate::media::framing::{fit_i420, Size};
use crate::media::rtc::I420View;

/// The one size that OBS's camera tells to apps.
const OUT: Size = Size {
    width: 1920,
    height: 1080,
};
const OBS: &str = "7626645E-4425-469E-9D8B-97E0FA59AC75";
/// NV12 with video levels: `420v`.
const FORMAT: u32 = u32::from_be_bytes(*b"420v");

#[repr(C)]
struct Address {
    what: u32,
    scope: u32,
    element: u32,
}

impl Address {
    fn of(what: &[u8; 4]) -> Self {
        Self {
            what: u32::from_be_bytes(*what),
            scope: u32::from_be_bytes(*b"glob"),
            element: 0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Time {
    value: i64,
    scale: i32,
    flags: u32,
    epoch: i64,
}

#[repr(C)]
struct Timing {
    lasts: Time,
    shown: Time,
    decoded: Time,
}

type Altered = extern "C" fn(u32, *mut c_void, *mut c_void);

#[link(name = "CoreMediaIO", kind = "framework")]
extern "C" {
    fn CMIOObjectGetPropertyDataSize(
        id: u32,
        a: *const Address,
        q: u32,
        qd: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn CMIOObjectGetPropertyData(
        id: u32,
        a: *const Address,
        q: u32,
        qd: *const c_void,
        size: u32,
        used: *mut u32,
        to: *mut c_void,
    ) -> i32;
    fn CMIOStreamCopyBufferQueue(
        stream: u32,
        altered: Altered,
        me: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn CMIODeviceStartStream(device: u32, stream: u32) -> i32;
    fn CMIODeviceStopStream(device: u32, stream: u32) -> i32;
}

#[link(name = "CoreMedia", kind = "framework")]
extern "C" {
    fn CMSimpleQueueEnqueue(queue: *mut c_void, what: *const c_void) -> i32;
    fn CMVideoFormatDescriptionCreateForImageBuffer(
        a: *const c_void,
        picture: *const c_void,
        out: *mut *const c_void,
    ) -> i32;
    fn CMSampleBufferCreateReadyWithImageBuffer(
        a: *const c_void,
        picture: *const c_void,
        format: *const c_void,
        timing: *const Timing,
        out: *mut *const c_void,
    ) -> i32;
    fn CMClockGetHostTimeClock() -> *mut c_void;
    fn CMClockGetTime(clock: *mut c_void) -> Time;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(what: *const c_void);
}

fn list(id: u32, what: &[u8; 4]) -> Vec<u32> {
    let a = Address::of(what);
    let mut size = 0;
    // SAFETY: the list has exactly the size that the system named.
    unsafe {
        if CMIOObjectGetPropertyDataSize(id, &a, 0, null(), &mut size) != 0 {
            return Vec::new();
        }
        let mut all = vec![0u32; size as usize / 4];
        let mut used = 0;
        if CMIOObjectGetPropertyData(id, &a, 0, null(), size, &mut used, all.as_mut_ptr().cast())
            != 0
        {
            return Vec::new();
        }
        all.truncate(used as usize / 4);
        all
    }
}

fn text(id: u32, what: &[u8; 4]) -> Option<String> {
    let a = Address::of(what);
    let mut got: *mut CFString = null_mut();
    let mut used = 0;
    let size = size_of::<*mut CFString>() as u32;
    // SAFETY: these properties are strings that the caller has to release.
    unsafe {
        let r =
            CMIOObjectGetPropertyData(id, &a, 0, null(), size, &mut used, (&raw mut got).cast());
        let s = std::ptr::NonNull::new(got)?;
        let s = CFRetained::from_raw(s);
        (r == 0).then(|| s.to_string())
    }
}

/// The camera of OBS and the stream that takes pictures.
fn camera() -> Option<(u32, u32)> {
    /// `kCMIOObjectSystemObject`
    const SYSTEM: u32 = 1;
    let device = list(SYSTEM, b"dev#").into_iter().find(|d| {
        text(*d, b"uid ").is_some_and(|u| u.eq_ignore_ascii_case(OBS))
            || text(*d, b"lnam").is_some_and(|n| n == "OBS Virtual Camera")
    })?;
    // The first one gives pictures to apps, the second one takes them.
    let stream = *list(device, b"stm#").get(1)?;
    Some((device, stream))
}

pub fn has_camera() -> bool {
    camera().is_some()
}

pub struct MacOsVCam {
    size: (u32, u32),
    device: u32,
    stream: u32,
    queue: *mut c_void,
}

// SAFETY: the queue may be filled from any thread, and only one at a time has this.
unsafe impl Send for MacOsVCam {}

extern "C" fn taken(_: u32, _: *mut c_void, _: *mut c_void) {}

impl MacOsVCam {
    pub fn open(size: (u32, u32), _fps: u32) -> Result<Self, VCamError> {
        let (device, stream) = camera()
            .ok_or_else(|| VCamError::NeedsSetup("Set up the camera of OBS once.".to_owned()))?;
        let mut queue = null_mut();
        // SAFETY: the callback does nothing, and the queue is released in `drop`.
        let r = unsafe { CMIOStreamCopyBufferQueue(stream, taken, null_mut(), &mut queue) };
        if r != 0 || queue.is_null() {
            return Err(VCamError::Io(format!("camera queue: {r}")));
        }
        let me = Self {
            size,
            device,
            stream,
            queue,
        };
        // SAFETY: both ids were just listed.
        let r = unsafe { CMIODeviceStartStream(device, stream) };
        if r != 0 {
            return Err(VCamError::Io(format!("camera start: {r}")));
        }
        Ok(me)
    }
}

/// A picture that other programs can look into without a copy.
fn picture(p: &I420View<'_>) -> Result<CFRetained<CVPixelBuffer>, VCamError> {
    let failed = |r: i32| VCamError::Io(format!("camera picture: {r}"));
    let key = CFString::from_static_str("IOSurfaceProperties");
    let empty = CFDictionary::<CFString, CFType>::empty();
    let shared = CFDictionary::from_slices(&[&*key], &[&*empty]);
    let mut made: *mut CVPixelBuffer = null_mut();
    let (w, h) = (p.width as usize, p.height as usize);
    // SAFETY: `made` is ours when the call worked. Rows and planes stay in the sizes that the
    // picture itself names, and it is locked while we write.
    unsafe {
        let r = CVPixelBufferCreate(
            None,
            w,
            h,
            FORMAT,
            Some(shared.as_ref()),
            std::ptr::NonNull::from(&mut made),
        );
        let b = std::ptr::NonNull::new(made).ok_or(failed(r))?;
        let b = CFRetained::from_raw(b);
        let r = CVPixelBufferLockBaseAddress(&b, CVPixelBufferLockFlags(0));
        if r != 0 {
            return Err(failed(r));
        }
        let y = CVPixelBufferGetBaseAddressOfPlane(&b, 0).cast::<u8>();
        let step = CVPixelBufferGetBytesPerRowOfPlane(&b, 0);
        for row in 0..h {
            std::slice::from_raw_parts_mut(y.add(row * step), w)
                .copy_from_slice(&p.y[row * p.y_stride..][..w]);
        }
        let c = CVPixelBufferGetBaseAddressOfPlane(&b, 1).cast::<u8>();
        let step = CVPixelBufferGetBytesPerRowOfPlane(&b, 1);
        for row in 0..h / 2 {
            let out = std::slice::from_raw_parts_mut(c.add(row * step), w / 2 * 2);
            let (u, v) = (&p.u[row * p.u_stride..], &p.v[row * p.v_stride..]);
            for (pair, (u, v)) in out.chunks_exact_mut(2).zip(u.iter().zip(v)) {
                pair[0] = *u;
                pair[1] = *v;
            }
        }
        CVPixelBufferUnlockBaseAddress(&b, CVPixelBufferLockFlags(0));
        Ok(b)
    }
}

impl VCam for MacOsVCam {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError> {
        check_size(self.size, p)?;
        let made = if (p.width, p.height) == (OUT.width, OUT.height) {
            picture(p)?
        } else {
            let mut packed = Vec::new();
            super::pack(p, &mut packed);
            let mut f = Frame::new_blank(p.width, p.height, 0);
            let (y, c) = packed.split_at(f.y.len());
            let (u, v) = c.split_at(f.u.len());
            f.y.copy_from_slice(y);
            f.u.copy_from_slice(u);
            f.v.copy_from_slice(v);
            picture(&fit_i420(&f, 0, OUT, None).as_view())?
        };
        let at = CFRetained::as_ptr(&made)
            .as_ptr()
            .cast::<c_void>()
            .cast_const();
        let (mut format, mut sample) = (null(), null());
        // SAFETY: everything that is made here is released here, except the sample that the queue
        // took: whoever takes it out releases it.
        unsafe {
            if CMVideoFormatDescriptionCreateForImageBuffer(null(), at, &mut format) != 0 {
                return Err(VCamError::Io("camera format".to_owned()));
            }
            let none = Time {
                value: 0,
                scale: 0,
                flags: 0,
                epoch: 0,
            };
            let timing = Timing {
                lasts: none,
                shown: CMClockGetTime(CMClockGetHostTimeClock()),
                decoded: none,
            };
            let r =
                CMSampleBufferCreateReadyWithImageBuffer(null(), at, format, &timing, &mut sample);
            CFRelease(format);
            if r != 0 || sample.is_null() {
                return Err(VCamError::Io(format!("camera sample: {r}")));
            }
            // A full queue means that nobody looks right now, so this picture is dropped.
            if CMSimpleQueueEnqueue(self.queue, sample) != 0 {
                CFRelease(sample);
            }
        }
        Ok(())
    }

    /// macOS does not tell.
    fn used_by(&self) -> Option<String> {
        None
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

impl Drop for MacOsVCam {
    fn drop(&mut self) {
        // SAFETY: the stream and the queue are ours since `open`.
        unsafe {
            CMIODeviceStopStream(self.device, self.stream);
            CFRelease(self.queue);
        }
    }
}

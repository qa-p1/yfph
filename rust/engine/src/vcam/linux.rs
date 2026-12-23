//! The camera other apps see on Linux: a device of v4l2loopback called "yfph Camera".

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

use super::{check_size, pack, VCam, VCamError};
use crate::media::rtc::I420View;

/// Finds our device by the name that setup gave it.
pub fn find_yfph_video_device() -> Option<PathBuf> {
    let entries = std::fs::read_dir("/sys/devices/virtual/video4linux").ok()?;
    entries.flatten().find_map(|e| {
        let name = std::fs::read_to_string(e.path().join("name")).ok()?;
        name.to_lowercase()
            .contains("yfph")
            .then(|| Path::new("/dev").join(e.file_name()))
    })
}

pub struct LinuxVCam {
    size: (u32, u32),
    at: PathBuf,
    file: File,
    packed: Vec<u8>,
}

/// `struct v4l2_format`, filled in for a video output. The kernel's union is 200 bytes and begins
/// at 8.
#[repr(C, align(8))]
struct Format {
    kind: u32,
    _gap: u32,
    width: u32,
    height: u32,
    pixels: u32,
    field: u32,
    line: u32,
    bytes: u32,
    colors: u32,
    _rest: [u32; 43],
}

/// `struct v4l2_streamparm` for a video output.
#[repr(C)]
struct Pace {
    kind: u32,
    can: u32,
    mode: u32,
    seconds: u32,
    pictures: u32,
    _rest: [u32; 46],
}

const VIDEO_OUTPUT: u32 = 2;
const SET_FORMAT: libc::c_ulong = 0xc0d0_5605;
const SET_PACE: libc::c_ulong = 0xc0cc_5616;

impl LinuxVCam {
    pub fn open(size: (u32, u32), fps: u32) -> Result<Self, VCamError> {
        let at = find_yfph_video_device()
            .ok_or_else(|| VCamError::NeedsSetup("Set up yfph Camera once.".to_owned()))?;
        let io = |e: std::io::Error| VCamError::Io(format!("{}: {e}", at.display()));
        // Asking for the format needs reading too.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&at)
            .map_err(io)?;
        let mut f = Format {
            kind: VIDEO_OUTPUT,
            _gap: 0,
            width: size.0,
            height: size.1,
            pixels: u32::from_le_bytes(*b"YU12"),
            field: 1,
            line: size.0,
            bytes: size.0 * size.1 * 3 / 2,
            colors: 3,
            _rest: [0; 43],
        };
        // SAFETY: the number belongs to this struct, whose size it carries, and the file is open.
        if unsafe { libc::ioctl(file.as_raw_fd(), SET_FORMAT as _, &mut f) } < 0 {
            return Err(io(std::io::Error::last_os_error()));
        }
        if (f.width, f.height) != size {
            // Another app holds the camera with the size it had before.
            return Err(VCamError::Io(format!(
                "{} stays at {}x{} until the app that uses it lets go",
                at.display(),
                f.width,
                f.height
            )));
        }
        let mut p = Pace {
            kind: VIDEO_OUTPUT,
            can: 0,
            mode: 0,
            seconds: 1,
            pictures: fps.max(1),
            _rest: [0; 46],
        };
        // SAFETY: as above. Only a hint for apps, so a refusal does not matter.
        unsafe { libc::ioctl(file.as_raw_fd(), SET_PACE as _, &mut p) };
        Ok(Self {
            size,
            at,
            file,
            packed: Vec::new(),
        })
    }
}

impl VCam for LinuxVCam {
    fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError> {
        check_size(self.size, p)?;
        self.packed.clear();
        pack(p, &mut self.packed);
        self.file
            .write_all(&self.packed)
            .map_err(|e| VCamError::Io(e.to_string()))
    }

    fn used_by(&self) -> Option<String> {
        who_opened(&self.at)
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }
}

/// The first other program of this person that has the file open.
pub fn who_opened(at: &Path) -> Option<String> {
    let me = std::process::id().to_string();
    for p in std::fs::read_dir("/proc").ok()?.flatten() {
        let name = p.file_name();
        let pid = name.to_string_lossy();
        if pid == me || !pid.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let Ok(open) = std::fs::read_dir(p.path().join("fd")) else {
            continue;
        };
        if open
            .flatten()
            .any(|f| std::fs::read_link(f.path()).is_ok_and(|l| l == at))
        {
            let app = std::fs::read_to_string(p.path().join("comm")).ok()?;
            return Some(crate::apps::privacy::nice(app.trim()));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_structs_are_as_big_as_the_kernel_wants() {
        assert_eq!(size_of::<Format>(), 208);
        assert_eq!((SET_FORMAT >> 16) & 0x3fff, 208);
        assert_eq!(size_of::<Pace>(), 204);
        assert_eq!((SET_PACE >> 16) & 0x3fff, 204);
    }

    #[test]
    fn finds_the_program_that_holds_a_file() {
        let at = std::env::temp_dir().join(format!("yfph-open-{}", std::process::id()));
        std::fs::write(&at, "x").unwrap();
        assert_eq!(who_opened(&at), None);
        let mut held = std::process::Command::new("sleep")
            .arg("5")
            .stdin(File::open(&at).unwrap())
            .spawn()
            .unwrap();
        let by = who_opened(&at);
        held.kill().unwrap();
        held.wait().unwrap();
        std::fs::remove_file(&at).unwrap();
        assert_eq!(by.map(|b| b.to_lowercase()), Some("sleep".to_owned()));
    }
}

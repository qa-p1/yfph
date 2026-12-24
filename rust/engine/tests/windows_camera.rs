//! The pipe that brings pictures to the camera library of Windows.
#![cfg(target_os = "windows")]

use std::fs::File;
use std::io::Read;
use std::time::Duration;

use yfph_engine::media::frame::Frame;
use yfph_engine::vcam::windows::WindowsVCam;
use yfph_engine::vcam::VCam;

fn reader() -> File {
    // The next door opens a moment after somebody came in.
    for _ in 0..100 {
        if let Ok(f) = File::open(r"\\.\pipe\yfph-cam") {
            return f;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("nobody opens the pipe");
}

#[test]
fn every_reader_gets_whole_pictures_and_the_camera_can_open_again() {
    for round in 0..2u8 {
        let mut cam = WindowsVCam::serve((64, 36)).expect("open the camera");
        assert_eq!(cam.used_by(), None);
        let mut a = reader();
        let mut b = reader();
        std::thread::sleep(Duration::from_millis(100));
        assert!(cam.used_by().is_some());
        let mut f = Frame::new_blank(64, 36, 1);
        for n in 0..3u8 {
            f.y.fill(100 + round * 10 + n);
            f.u.fill(90);
            f.v.fill(160);
            cam.push(&f.as_view()).expect("send a picture");
            for r in [&mut a, &mut b] {
                let mut all = vec![0u8; 16 + 64 * 36 * 3 / 2];
                r.read_exact(&mut all).expect("read a picture");
                assert_eq!(&all[..4], b"YFPH");
                assert_eq!(all[4..8], 64u32.to_le_bytes());
                assert_eq!(all[8..12], 36u32.to_le_bytes());
                assert_eq!(all[12..16], (64u32 * 36 * 3 / 2).to_le_bytes());
                assert_eq!(all[16], 100 + round * 10 + n);
                assert_eq!(all[16 + 64 * 36], 90);
                assert_eq!(all.last(), Some(&160));
            }
        }
        assert!(cam.push(&Frame::new_blank(32, 18, 1).as_view()).is_err());
        drop(cam);
        assert_eq!(a.read(&mut [0; 1]).unwrap_or(0), 0, "it ends for readers");
        std::thread::sleep(Duration::from_millis(100));
    }
}

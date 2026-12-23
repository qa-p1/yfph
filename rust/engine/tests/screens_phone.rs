//! Integration tests for Groups D (Virtual screens, ScreenSender, Pen, Video wall/Class share) and P (Edge handoff).

use std::time::{Duration, Instant};

use yfph_engine::edge::{ControlTarget, EdgeHandoff, ScreenEdge};
use yfph_engine::input::RecordingInput;
use yfph_engine::media::screen::{ScreenCapture, ScreenError, ScreenFrame, ScreenSource};
use yfph_engine::media::screen_sender::{ScreenQuality, ScreenSender};
use yfph_engine::pen::{map_aspect_preserving, PenEvent, PenRect, PenSession, RecordingPenSink};
use yfph_engine::vscreen::linux::{detect_linux_backend, LinuxVScreenBackend};
use yfph_engine::vscreen::{ManagedVScreens, RecordingVScreens, ScreenSpec};
use yfph_engine::wall::{find_tiles, ClassShare, WallPhoto};

#[test]
fn d1_vscreens_crash_orphan_cleanup_and_linux_backend_detection() {
    let dir = std::env::temp_dir().join(format!(
        "yfph_vscreen_test_{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("mkdir");

    // Simulate a crash by writing an orphan vscreens.json record directly
    std::fs::write(dir.join("vscreens.json"), r#"["orphan-monitor-9"]"#).expect("write orphan");

    let mut mgr = ManagedVScreens::open(RecordingVScreens::default(), &dir);
    assert_eq!(mgr.inner().removed_ids.len(), 1);
    assert_eq!(mgr.inner().removed_ids[0].0, "orphan-monitor-9");

    let id = mgr
        .add(ScreenSpec {
            width: 1920,
            height: 1080,
            hz: 60,
            scale: 1.0,
            name: "Phone 2".to_string(),
        })
        .expect("add");
    assert_eq!(mgr.list().len(), 1);
    mgr.remove(&id).expect("remove");
    assert!(mgr.list().is_empty());

    assert_eq!(
        detect_linux_backend("wayland", "Hyprland"),
        LinuxVScreenBackend::Hyprland
    );
    assert_eq!(
        detect_linux_backend("wayland", "sway"),
        LinuxVScreenBackend::Sway
    );
    assert_eq!(
        detect_linux_backend("wayland", "GNOME"),
        LinuxVScreenBackend::PortalVirtual
    );
    assert_eq!(
        detect_linux_backend("x11", "GNOME"),
        LinuxVScreenBackend::MirrorOnly
    );
    let _ = std::fs::remove_dir_all(&dir);
}

struct FakeCapture {
    frames: Vec<Result<Option<ScreenFrame>, ScreenError>>,
    idx: usize,
}

impl ScreenCapture for FakeCapture {
    fn next_frame(&mut self) -> Result<Option<ScreenFrame>, ScreenError> {
        if self.idx >= self.frames.len() {
            return Ok(None);
        }
        let res = self.frames[self.idx].clone();
        self.idx += 1;
        res
    }
}

#[test]
fn d2_screen_sender_still_under_50kbps_300ms_refresh_cursor_and_closed_window() {
    let base = ScreenFrame {
        width: 32,
        height: 32,
        rgba: vec![40u8; 32 * 32 * 4],
        cursor: Some((8, 8)),
    };
    let cap = FakeCapture {
        frames: vec![
            Ok(Some(base.clone())),
            Ok(Some(base.clone())), // 50ms still -> skipped
            Ok(Some(base.clone())), // 350ms still -> 1 full-quality refresh
            Ok(Some(base.clone())), // 1000ms still -> skipped
            Err(ScreenError::WindowClosed),
        ],
        idx: 0,
    };

    let t0 = Instant::now();
    let mut sender = ScreenSender::start(
        ScreenSource::Window {
            id: "win-1".to_string(),
        },
        "phone-1",
        ScreenQuality {
            sharpness: 0.85,
            smoothness_fps: 60,
        },
        cap,
    );

    // First frame emitted with cursor composited directly into RGBA at (8,8)
    let first = sender.poll(t0).expect("first").expect("frame");
    let cursor_idx = (8 * 32 + 8) * 4;
    assert_eq!(first.frame.rgba[cursor_idx], 16); // dark cursor border drawn!
    let bytes_after_first = sender.bytes_sent();

    // Still at 50 ms -> skipped (0 bytes)
    assert!(sender
        .poll(t0 + Duration::from_millis(50))
        .expect("50ms")
        .is_none());

    // Still at 350 ms -> single full-quality refresh (~4 KB = 32 kbit < 50 kbps over 1s!)
    let refresh = sender
        .poll(t0 + Duration::from_millis(350))
        .expect("350ms")
        .expect("refresh");
    assert!(refresh.full_quality);

    // Still at 1000 ms -> skipped again
    assert!(sender
        .poll(t0 + Duration::from_millis(1000))
        .expect("1s")
        .is_none());

    // Total still-period bitrate over 1 second is strictly < 50 kbps!
    let still_bytes = sender.bytes_sent() - bytes_after_first;
    let still_kbps = (still_bytes as f64 * 8.0) / 1000.0;
    assert!(
        still_kbps < 50.0,
        "still bitrate {still_kbps} kbps exceeded 50 kbps"
    );

    // Closed window returns plain ScreenError::WindowClosed
    let closed = sender.poll(t0 + Duration::from_millis(1100));
    assert_eq!(closed.err(), Some(ScreenError::WindowClosed));
}

#[test]
fn d5_pen_aspect_preserving_area_and_link_drop_lifts_pen() {
    // 4:3 tablet mapped onto 16:9 monitor preserves circular aspect ratio (equal px per unit!)
    let target = PenRect {
        x: 0.0,
        y: 0.0,
        w: 1920.0,
        h: 1080.0,
    };
    let (x0, y0) = map_aspect_preserving(0.0, 0.0, 4.0 / 3.0, target);
    let (x1, y1) = map_aspect_preserving(1.0, 1.0, 4.0 / 3.0, target);
    let mapped_aspect = (x1 - x0) / (y1 - y0);
    assert!((mapped_aspect - 4.0 / 3.0).abs() < 0.01);

    // Link drop immediately emits pen lift (`down: false, pressure: 0.0`)
    let mut sess = PenSession::new(RecordingPenSink::default(), target);
    sess.feed(PenEvent {
        x: 0.5,
        y: 0.5,
        pressure: 0.8,
        tilt_x: 10,
        tilt_y: -5,
        eraser: false,
        hover: true,
        down: true,
    });
    sess.on_link_lost();
    let last = sess.sink().events.last().expect("lift event").0;
    assert!(!last.down);
    assert!(!last.hover);
    assert_eq!(last.pressure, 0.0);
}

#[test]
fn d6_wall_finds_five_slanted_markers_within_2_percent_and_class_share_30_viewer_limit() {
    // Render 5 synthetic slanted white screen markers into a 400x300 dark photo
    let w = 400usize;
    let h = 300usize;
    let mut luma = vec![15u8; w * h];
    let expected_centers = [
        (80.0f32, 70.0f32),
        (200.0, 75.0),
        (320.0, 80.0),
        (130.0, 210.0),
        (270.0, 215.0),
    ];
    let slant = 8.0f32.to_radians();
    let (c, s) = (slant.cos(), slant.sin());
    for &(cx, cy) in &expected_centers {
        for py in 0..h {
            for px in 0..w {
                let dx = px as f32 - cx;
                let dy = py as f32 - cy;
                let rx = dx * c + dy * s;
                let ry = -dx * s + dy * c;
                if rx.abs() <= 24.0 && ry.abs() <= 16.0 {
                    luma[py * w + px] = 245;
                }
            }
        }
    }

    let tiles = find_tiles(&WallPhoto {
        width: w as u32,
        height: h as u32,
        luma,
    });
    assert_eq!(tiles.len(), 5);
    for &(ecx, ecy) in &expected_centers {
        let nx = ecx / w as f32;
        let ny = ecy / h as f32;
        let best_dist = tiles
            .iter()
            .map(|t| {
                let tx = t.src.x + t.src.w * 0.5;
                let ty = t.src.y + t.src.h * 0.5;
                ((tx - nx).powi(2) + (ty - ny).powi(2)).sqrt()
            })
            .fold(f32::INFINITY, f32::min);
        assert!(best_dist < 0.02, "marker center error {best_dist} >= 2%");
    }

    // Class share: up to 30 viewers, 5 fps above 6, 31st gets clear error message
    let mut share = ClassShare::new();
    let key = share.key().to_string();
    assert!(share.join("bad-key", "v0").is_err());
    for i in 1..=30 {
        let count = share.join(&key, &format!("v{i}")).expect("join <= 30");
        assert_eq!(count, i);
        if i <= 6 {
            assert_eq!(share.target_fps(), 30);
        } else {
            assert_eq!(share.target_fps(), 5);
        }
    }
    let err31 = share.join(&key, "v31").expect_err("31st viewer rejected");
    assert!(err31.contains("30"));
}

#[test]
fn p3_edge_handoff_200ms_push_and_return_releases_all_keys_on_ctrl_alt_home_and_sleep() {
    let t0 = Instant::now();
    let mut edge = EdgeHandoff::new(
        ScreenEdge::Right,
        "laptop-2",
        RecordingInput::default(),
        RecordingInput::default(),
    );

    // Brief 100 ms brush against edge does NOT switch yet
    assert!(!edge.feed_edge_push(true, t0));
    assert!(!edge.feed_edge_push(true, t0 + Duration::from_millis(100)));
    assert_eq!(edge.target(), &ControlTarget::Local);

    // Sustained 200 ms push switches to peer and releases local keys
    assert!(edge.feed_edge_push(true, t0 + Duration::from_millis(200)));
    assert_eq!(
        edge.target(),
        &ControlTarget::Remote {
            computer_id: "laptop-2".to_string()
        }
    );

    // Hold a key on remote, then peer sleeps -> instant return + remote released!
    edge.send_key(0x04, true, false, false);
    edge.on_peer_slept();
    assert_eq!(edge.target(), &ControlTarget::Local);
    assert!(edge.remote().held_keys.is_empty());
    assert!(edge.local().held_keys.is_empty());

    // Push again and press Ctrl+Alt+Home -> instant return to local!
    assert!(
        edge.feed_edge_push(true, t0 + Duration::from_millis(500))
            || edge.feed_edge_push(true, t0 + Duration::from_millis(750))
    );
    assert!(matches!(edge.target(), ControlTarget::Remote { .. }));
    edge.send_key(0x05, true, false, false);
    edge.send_key(0x4A, true, true, true); // Ctrl+Alt+Home
    assert_eq!(edge.target(), &ControlTarget::Local);
    assert!(edge.remote().held_keys.is_empty());
}

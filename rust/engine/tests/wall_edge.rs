//! Finding the screens of a video wall in a photo, sharing to a class, and one keyboard for two
//! computers.

use std::time::{Duration, Instant};

use yfph_engine::edge::{ControlTarget, EdgeHandoff, ScreenEdge};
use yfph_engine::input::RecordingInput;
use yfph_engine::wall::{find_tiles, ClassShare, WallPhoto};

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

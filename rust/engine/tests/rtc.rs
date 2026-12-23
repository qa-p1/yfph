//! Tests for Group M (M3 Streams, M4 Framing/VCam, M5 CameraLook Fx, M6 VoiceChain/DriftBuffer,
//! and M7 PreviewEncoder).

use std::f32::consts::TAU;
use std::net::SocketAddr;
use std::path::Path;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use yfph_core::message::Message;
use yfph_engine::media::framing::{fit_i420, place, reconnecting_still, Size};
use yfph_engine::media::fx::follow::FaceFollower;
use yfph_engine::media::fx::{CameraLook, Fx};
use yfph_engine::media::preview::{PreviewEncoder, MAX_PREVIEW_WIDTH};
use yfph_engine::media::rtc::{Frame, LocalSender, Receiver};
use yfph_engine::media::voice::{
    DriftBuffer, MicMode, MicSettings, VoiceChain, BLOCK_LEN, SAMPLE_RATE,
};
use yfph_engine::vcam::{RecordingCam, VCam};
use yfph_engine::vmic::{RecordingMic, VMic};

#[tokio::test]
async fn m3_hundred_numbered_frames_arrive_in_order_and_newest_wins_when_slow() {
    let (out_tx, mut out_rx) = mpsc::channel(64);
    let mut rx = Receiver::new("cam", out_tx).expect("receiver");
    let mut video_watch = rx.video();

    let sender = LocalSender::new("cam").await.expect("sender");
    let offer = sender.create_offer(true);
    rx.on_message(&offer);

    // Confirm H.264 answer was emitted.
    let answer = out_rx.recv().await.expect("answer");
    match answer {
        Message::RtcAnswer { s, sdp } => {
            assert_eq!(s, "cam");
            assert!(sdp.contains("H264"));
        }
        other => panic!("expected RtcAnswer, got {other:?}"),
    }

    let dest = SocketAddr::from(([127, 0, 0, 1], rx.local_udp_port()));
    let mut seen_seqs = Vec::with_capacity(100);
    for expected in 1u64..=100 {
        let f = Frame::new_blank(32, 24, expected);
        sender.send_frame_to(dest, f).await.expect("send frame");
        video_watch.changed().await.expect("watch changed");
        let got = video_watch.borrow().clone().expect("some frame");
        seen_seqs.push(got.seq);
    }
    let expected_seqs: Vec<u64> = (1..=100).collect();
    assert_eq!(
        seen_seqs, expected_seqs,
        "100 numbered frames must arrive in order"
    );

    // Slow reader: push 25 frames directly without reading -> newest (#125) wins immediately!
    for seq in 101u64..=125 {
        rx.push_video_frame(Frame::new_blank(32, 24, seq));
    }
    video_watch.changed().await.expect("watch newest");
    let newest = video_watch.borrow().clone().expect("newest frame");
    assert_eq!(newest.seq, 125, "newest frame must win when reading slowly");
}

#[tokio::test]
async fn m3_early_ice_before_offer_is_queued_and_applied_after_offer() {
    let (out_tx, mut out_rx) = mpsc::channel(16);
    let mut rx = Receiver::new("cam", out_tx).expect("receiver");

    // ICE arrives BEFORE offer.
    rx.on_message(&Message::RtcIce {
        s: "cam".into(),
        c: "candidate:1 1 UDP 2122260223 127.0.0.1 54321 typ host".into(),
        mid: Some("0".into()),
        line: Some(0),
    });
    assert_eq!(rx.pending_ice_count(), 1);
    assert_eq!(rx.applied_ice_count(), 0);

    // Offer arrives -> answer sent and early ICE candidate flushed and applied!
    let sender = LocalSender::new("cam").await.expect("sender");
    rx.on_message(&sender.create_offer(false)); // VP8 fallback test too!
    let ans = out_rx.recv().await.expect("answer");
    match ans {
        Message::RtcAnswer { sdp, .. } => assert!(sdp.contains("VP8")),
        other => panic!("expected RtcAnswer, got {other:?}"),
    }
    assert_eq!(rx.pending_ice_count(), 0);
    assert_eq!(rx.applied_ice_count(), 1);
}

#[tokio::test]
async fn m3_stop_frees_everything_across_fifty_cycles() {
    for i in 0..50u64 {
        let (tx, _rx_out) = mpsc::channel(8);
        let mut r = Receiver::new("cam", tx).expect("receiver");
        let mut audio_cons = r.audio();
        r.push_video_frame(Frame::new_blank(320, 180, i + 1));
        assert_eq!(r.push_audio_samples(&[0.1; 480]), 480);
        let mut drained = 0;
        while audio_cons.pop().is_ok() {
            drained += 1;
        }
        assert_eq!(drained, 480);
        r.stop();
        assert!(r.video().borrow().is_none());
    }
}

#[test]
fn m4_place_exact_rects_for_16_9_4_3_and_9_16_in_all_four_rotations() {
    let out = Size {
        width: 1920,
        height: 1080,
    };
    let sources = [
        (
            "16:9",
            Size {
                width: 1920,
                height: 1080,
            },
        ),
        (
            "4:3",
            Size {
                width: 1600,
                height: 1200,
            },
        ),
        (
            "9:16",
            Size {
                width: 1080,
                height: 1920,
            },
        ),
    ];
    for (label, src) in sources {
        for rot in [0u16, 90, 180, 270] {
            let p = place(src, rot, out, None);
            assert!(p.dst.w > 0.0 && p.dst.h > 0.0, "{label} rot={rot}");
            assert!(
                p.dst.x >= 0.0 && p.dst.x + p.dst.w <= out.width as f32 + 0.5,
                "{label} rot={rot} x bounds: {:?}",
                p.dst
            );
            assert!(
                p.dst.y >= 0.0 && p.dst.y + p.dst.h <= out.height as f32 + 0.5,
                "{label} rot={rot} y bounds: {:?}",
                p.dst
            );
            // Effective portrait in landscape output must trigger blurred pillarbox.
            let is_upright = (p.rotated_src.width as f32 / p.rotated_src.height as f32) < 0.95;
            assert_eq!(
                p.pillarbox_blur, is_upright,
                "{label} rot={rot} pillarbox expectation"
            );
            if !is_upright {
                assert_eq!(p.dst.w as u32, out.width);
                assert_eq!(p.dst.h as u32, out.height);
            } else {
                assert_eq!(p.dst.h as u32, out.height);
                assert!(p.dst.w < out.width as f32);
            }
        }
    }
}

#[test]
fn m4_fixed_vcam_size_never_changes_across_rotation_lens_and_reconnecting_still() {
    let fixed = Size {
        width: 1280,
        height: 720,
    };
    let mut cam = RecordingCam::new((fixed.width, fixed.height));

    // Landscape 1080p -> fixed 720p
    let f1 = fit_i420(&Frame::new_blank(1920, 1080, 1), 0, fixed, None);
    cam.push(&f1.as_view()).expect("push landscape");

    // Rotated 90° upright phone -> fixed 720p with pillarbox
    let f2 = fit_i420(&Frame::new_blank(1920, 1080, 2), 90, fixed, None);
    cam.push(&f2.as_view()).expect("push rotated");

    // 4:3 front lens switch -> fixed 720p
    let f3 = fit_i420(&Frame::new_blank(1600, 1200, 3), 0, fixed, None);
    cam.push(&f3.as_view()).expect("push 4:3");

    // No frame for 2s -> reconnecting still pushed at 5 fps with exact fixed size
    let still = reconnecting_still(fixed, 4);
    cam.push(&still.as_view()).expect("push still");

    assert_eq!(cam.pushed_frames, 4);
    assert!(cam.observed_sizes.iter().all(|&s| s == (1280, 720)));
}

#[test]
fn m5_fx_bypass_is_byte_identical_when_off_and_blur_preserves_person() {
    let mut fx = Fx::new(Path::new("assets/models")).expect("fx init");
    let mut frame = Frame::new_blank(320, 180, 1);

    // Draw high-frequency checkerboard background + bright center person silhouette.
    let w = frame.width as usize;
    let h = frame.height as usize;
    for y in 0..h {
        for x in 0..w {
            let checker = if ((x / 4) + (y / 4)) % 2 == 0 {
                40
            } else {
                180
            };
            frame.y[y * w + x] = checker;
        }
    }
    // Center person rectangle (contrasting bright skin/shirt chroma).
    let uv_w = w.div_ceil(2);
    for y in 30..160 {
        for x in 110..210 {
            frame.y[y * w + x] = 210;
            frame.u[(y / 2) * uv_w + (x / 2)] = 95;
            frame.v[(y / 2) * uv_w + (x / 2)] = 158;
        }
    }

    // 1. Everything off -> byte-for-byte identical!
    let before = frame.clone();
    let t_off = fx.apply(&mut frame, &CameraLook::default());
    assert!(t_off.bypassed);
    assert_eq!(frame.y, before.y);
    assert_eq!(frame.u, before.u);
    assert_eq!(frame.v, before.v);

    // 2. Background blur -> person center pixels kept while striped background softens!
    let look = CameraLook {
        background: "blur".to_owned(),
        blur: 0.8,
        ..CameraLook::default()
    };
    let t_blur = fx.apply(&mut frame, &look);
    assert!(!t_blur.bypassed);

    // Person center pixel stays at ~210.
    let center_y = frame.y[90 * w + 160];
    assert!(
        (center_y as i32 - 210).abs() <= 4,
        "drawn test person center pixel should be preserved, got {center_y}"
    );

    // Background corner checkerboard contrast (originally 180 - 40 = 140) is blurred sharply down!
    let mut min_bg = 255u8;
    let mut max_bg = 0u8;
    for y in 8..32 {
        for x in 8..48 {
            let v = frame.y[y * w + x];
            min_bg = min_bg.min(v);
            max_bg = max_bg.max(v);
        }
    }
    assert!(
        (max_bg - min_bg) < 70,
        "background should be blurred (range was 140, now {})",
        max_bg - min_bg
    );
}

#[test]
fn m5_face_follow_clamps_motion_to_2_percent_and_zoom_to_2x() {
    let mut follower = FaceFollower::new();
    let (prev_x, _) = follower.current_center();
    let _crop = follower.step_toward(0.95, 0.2, 4.0); // extreme jump + 4x zoom request
    let (next_x, _) = follower.current_center();
    assert!(
        (next_x - prev_x).abs() <= 0.0201,
        "follow moved {:.4} (> 2% width)",
        (next_x - prev_x).abs()
    );
    for _ in 0..200 {
        let _ = follower.step_toward(0.95, 0.2, 4.0);
    }
    assert!(
        follower.current_zoom() <= 2.0001,
        "follow zoom must never exceed 2.0x, got {}",
        follower.current_zoom()
    );
}

#[test]
fn m6_voice_chain_silence_limiter_denoise_agc_and_one_hour_drift() {
    // 1. Silent block stays silent.
    let mut chain = VoiceChain::new();
    let mut silent = [0.0f32; BLOCK_LEN];
    let lvl = chain.process(&mut silent);
    assert_eq!(lvl, 0.0);
    assert!(silent.iter().all(|&s| s == 0.0));

    // 2. Peak limiter never exceeds 0.98 even on massive input.
    chain.set(&MicSettings {
        denoise: false,
        steady: false,
        ..MicSettings::default()
    });
    let mut loud = [5.0f32; BLOCK_LEN];
    chain.process(&mut loud);
    assert!(
        loud.iter().all(|&s| s.abs() <= 0.98),
        "limiter output must never exceed 0.98"
    );

    // 3. Denoise improves 1 kHz tone + white noise SNR by >= 10 dB.
    let mut dn_chain = VoiceChain::new();
    dn_chain.set(&MicSettings {
        mode: MicMode::Always,
        denoise: true,
        steady: false,
        ..MicSettings::default()
    });
    let mut lcg: u64 = 0x1234_5678_9ABC_DEF0;
    let mut next_noise = || -> f32 {
        lcg = lcg.wrapping_mul(6364136223846793005).wrapping_add(1);
        let v = ((lcg >> 33) as f32 / (u32::MAX as f32)) * 2.0 - 1.0;
        v * 0.04
    };

    // Measure noise floor attenuation with nnnoiseless over pure white noise vs 1 kHz tone + white noise.
    let mut noise_in_pow = 0.0f64;
    let mut noise_out_pow = 0.0f64;
    let mut tone_out_pow = 0.0f64;
    let mut phase = 0.0f32;
    let inc = TAU * 1000.0 / SAMPLE_RATE as f32;

    // Warm up RNNoise on pure white noise (50 blocks = 500 ms), measure last 20 blocks.
    for b in 0..70 {
        let mut blk = [0.0f32; BLOCK_LEN];
        for s in &mut blk {
            *s = next_noise();
        }
        let in_p: f64 = blk.iter().map(|&x| (x as f64) * (x as f64)).sum();
        dn_chain.process(&mut blk);
        let out_p: f64 = blk.iter().map(|&x| (x as f64) * (x as f64)).sum();
        if b >= 50 {
            noise_in_pow += in_p;
            noise_out_pow += out_p;
        }
    }
    // Now feed 1 kHz tone + same white noise for 50 blocks, measure last 20 blocks.
    for b in 0..50 {
        let mut blk = [0.0f32; BLOCK_LEN];
        for s in &mut blk {
            *s = phase.sin() * 0.25 + next_noise();
            phase = (phase + inc) % TAU;
        }
        dn_chain.process(&mut blk);
        if b >= 30 {
            tone_out_pow += blk.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>();
        }
    }
    let noise_drop_db = 10.0 * (noise_in_pow / noise_out_pow.max(1e-12)).log10();
    let snr_out_db = 10.0 * (tone_out_pow / noise_out_pow.max(1e-12)).log10();
    assert!(
        noise_drop_db >= 10.0 && snr_out_db >= 15.0,
        "expected >=10 dB noise reduction (got drop={noise_drop_db:.1} dB, snr={snr_out_db:.1} dB)"
    );

    // 4. Steady volume brings -30 dB and -6 dB speech within 4 dB of each other.
    let measure_agc_db = |amp: f32| -> f32 {
        let mut c = VoiceChain::new();
        c.set(&MicSettings {
            denoise: false,
            steady: true,
            ..MicSettings::default()
        });
        let mut p = 0.0f32;
        let step = TAU * 300.0 / SAMPLE_RATE as f32;
        let mut last_rms = 0.0f32;
        for _ in 0..80 {
            let mut blk = [0.0f32; BLOCK_LEN];
            for s in &mut blk {
                *s = p.sin() * amp;
                p = (p + step) % TAU;
            }
            last_rms = c.process(&mut blk);
        }
        20.0 * last_rms.max(1e-6).log10()
    };
    let db_quiet = measure_agc_db(0.0316); // -30 dBFS
    let db_loud = measure_agc_db(0.501); // -6 dBFS
    assert!(
        (db_loud - db_quiet).abs() <= 4.0,
        "AGC must bring -30 dB ({db_quiet:.1} dB) and -6 dB ({db_loud:.1} dB) within 4 dB"
    );

    // 5. One FULL HOUR (360,000 blocks) with +100 ppm fast clock keeps DriftBuffer in [10 ms, 40 ms]!
    let mut drift = DriftBuffer::new(20);
    // Pre-fill 20 ms (960 samples).
    drift.push(&vec![0.1f32; 960]);
    let mut out = [0.0f32; BLOCK_LEN];
    let mut extra_acc = 0.0f64;
    let mut min_ms = f32::MAX;
    let mut max_ms = 0.0f32;
    let mut mic = RecordingMic::new();
    let block_480 = [0.1f32; BLOCK_LEN];
    let block_481 = [0.1f32; BLOCK_LEN + 1];

    for step in 0..360_000usize {
        // +100 ppm = 0.048 extra samples per 480-sample block.
        extra_acc += 0.048;
        if extra_acc >= 1.0 {
            extra_acc -= 1.0;
            drift.push(&block_481);
        } else {
            drift.push(&block_480);
        }
        drift.pull(&mut out);
        if step % 1000 == 0 {
            mic.push(&out).expect("record");
            let ms = drift.buffered_ms();
            min_ms = min_ms.min(ms);
            max_ms = max_ms.max(ms);
        }
    }
    assert!(
        min_ms >= 10.0 && max_ms <= 40.0,
        "1-hour +100ppm drift buffer went outside [10, 40] ms: min={min_ms:.2} ms, max={max_ms:.2} ms"
    );
}

#[test]
fn m7_preview_respects_15fps_640w_zero_when_unwatched() {
    let mut enc = PreviewEncoder::new();
    let frame_1080p = Frame::new_blank(1920, 1080, 1);
    let t0 = Instant::now();

    // No watchers -> emits nothing.
    assert!(enc
        .encode_if_due(&"phone-1".into(), &frame_1080p, t0)
        .is_none());

    // Add watcher -> emits <= 640 wide, and caps rate to <= 15 fps across 1 second of 60 fps input.
    enc.add_watcher();
    let mut emitted = 0usize;
    for i in 0..60u64 {
        let ts = t0 + Duration::from_millis(i * 16); // ~60 fps input
        if let Some(p) = enc.encode_if_due(&"phone-1".into(), &frame_1080p, ts) {
            assert!(p.width as u32 <= MAX_PREVIEW_WIDTH);
            assert_eq!(p.rgba.len(), (p.width as usize) * (p.height as usize) * 4);
            emitted += 1;
        }
    }
    assert!(
        (12..=15).contains(&emitted),
        "expected <= 15 preview frames in 1s, got {emitted}"
    );

    // Removing watcher stops emission immediately.
    enc.remove_watcher();
    assert!(enc
        .encode_if_due(&"phone-1".into(), &frame_1080p, t0 + Duration::from_secs(2))
        .is_none());
}

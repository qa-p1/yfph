//! Tests for Group A (A1 VoiceFx, A2 Clips, A3 Loopback/MuteGuard, A4 Mixer)
//! and Group V (V1 Director, V3 Win10/11 selector, V4 Tracker/VMC/VRM).

use std::f32::consts::TAU;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use yfph_engine::apps::mixer::{linux::parse_pactl_sink_inputs, mix_guest_mic, MixerRateLimiter};
use yfph_engine::avatar::{build_vmc_packets, validate_vrm_bytes};
use yfph_engine::media::clips::{decode_wav_mono_48k, Clips};
use yfph_engine::media::director::{Director, Pip, PipCorner};
use yfph_engine::media::framing::Size;
use yfph_engine::media::loopback::{Loopback, RecordingLoopback, SpeakerMuteGuard};
use yfph_engine::media::rtc::Frame;
use yfph_engine::media::voice::{BLOCK_LEN, SAMPLE_RATE};
use yfph_engine::media::voicefx::{Voice, VoiceFx};
use yfph_engine::track::{HeadPose, Pose, Tracker};
use yfph_engine::vcam::windows10::{select_windows_vcam_kind, WindowsVCamKind};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("rust")
        .parent()
        .expect("root")
        .to_path_buf()
}

#[test]
fn a1_voicefx_pitch_octave_me_bypass_smooth_switch_and_low_latency() {
    // 1. "Me" leaves samples completely unchanged.
    let mut fx = VoiceFx::new();
    let mut block = [0.0f32; BLOCK_LEN];
    for (i, s) in block.iter_mut().enumerate() {
        *s = ((i as f32) * 0.03).sin() * 0.4;
    }
    let before = block;
    fx.process(&mut block);
    assert_eq!(block, before, "\"Me\" preset must leave samples unchanged");

    // 2. +12 semitones turns 200 Hz into 400 Hz within 1%, and added latency < 30 ms.
    let mut octave = Voice::me();
    octave.id = "octave".to_owned();
    octave.pitch = 12.0;
    fx.set(&octave);
    assert!(
        fx.latency_ms() < 30.0,
        "added latency {} ms must be < 30 ms",
        fx.latency_ms()
    );

    let mut phase = 0.0f32;
    let inc = TAU * 200.0 / SAMPLE_RATE as f32;
    let mut steady = Vec::new();
    for b in 0..40 {
        let mut blk = [0.0f32; BLOCK_LEN];
        for s in &mut blk {
            *s = phase.sin() * 0.5;
            phase = (phase + inc) % TAU;
        }
        fx.process(&mut blk);
        if b >= 15 {
            steady.extend_from_slice(&blk);
        }
    }
    // Count positive-going zero crossings to measure fundamental frequency accurately.
    let mut crossings = 0usize;
    for w in steady.windows(2) {
        if w[0] <= 0.0 && w[1] > 0.0 {
            crossings += 1;
        }
    }
    let secs = steady.len() as f32 / SAMPLE_RATE as f32;
    let freq = crossings as f32 / secs;
    assert!(
        (freq - 400.0).abs() / 400.0 <= 0.01,
        "expected 200 Hz shifted +12 st -> 400 Hz within 1%, got {freq:.2} Hz"
    );

    // 3. Switching voices mid-speech produces no sample-to-sample jump > 0.1.
    let voices: Vec<Voice> = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("assets/voices.json")).expect("voices.json"),
    )
    .expect("parse voices.json");
    assert_eq!(voices.len(), 12);

    let mut fx2 = VoiceFx::new();
    let mut prev = 0.0f32;
    let mut max_jump = 0.0f32;
    let mut ph = 0.0f32;
    let stp = TAU * 220.0 / SAMPLE_RATE as f32;
    for b in 0..20 {
        if b == 5 {
            fx2.set(&voices[3]); // Robot
        } else if b == 12 {
            fx2.set(&voices[1]); // Deep
        }
        let mut blk = [0.0f32; BLOCK_LEN];
        for s in &mut blk {
            *s = ph.sin() * 0.25;
            ph = (ph + stp) % TAU;
        }
        fx2.process(&mut blk);
        for &s in &blk {
            max_jump = max_jump.max((s - prev).abs());
            prev = s;
        }
    }
    assert!(
        max_jump <= 0.1,
        "switching voices while talking caused jump {max_jump:.4} > 0.1"
    );
}

#[test]
fn a2_soundboard_dual_mix_eight_clips_limiter_30ms_fade_and_corrupt_file() {
    let mut clips = Clips::new();
    clips.call_volume = 0.8;
    clips.me_volume = 0.2;
    clips.duck_voice = true;

    // 1. Corrupt/unreadable data gives plain message and never causes a silence bug.
    let err = decode_wav_mono_48k(b"not a wav file").expect_err("corrupt wav must fail");
    assert!(!err.is_empty());

    // 2. Clip reaches both mixes at their respective volumes while ducking voice.
    clips
        .insert_samples("tone", vec![0.5f32; SAMPLE_RATE as usize])
        .expect("insert");
    clips.play("tone").expect("play");

    let mut voice = [0.0f32; BLOCK_LEN];
    let mut me = [0.0f32; BLOCK_LEN];
    clips.mix(&mut voice, &mut me);
    assert!(
        (voice[0] - 0.4).abs() < 0.02,
        "expected call mix ~0.4, got {}",
        voice[0]
    );
    assert!(
        (me[0] - 0.1).abs() < 0.02,
        "expected me mix ~0.1, got {}",
        me[0]
    );

    // 3. Eight simultaneous loud clips never exceed 0.98.
    clips.call_volume = 1.0;
    clips.me_volume = 1.0;
    for _ in 0..7 {
        clips.play("tone").expect("play 8 total");
    }
    assert_eq!(clips.active_count(), 8);
    let mut v8 = [0.4f32; BLOCK_LEN];
    let mut m8 = [0.4f32; BLOCK_LEN];
    clips.mix(&mut v8, &mut m8);
    assert!(v8.iter().all(|&s| s.abs() <= 0.98));
    assert!(m8.iter().all(|&s| s.abs() <= 0.98));

    // 4. stop_all fades out completely within 30 ms (3 blocks of 10 ms + cleanup).
    clips.stop_all();
    for _ in 0..4 {
        let mut v = [0.0f32; BLOCK_LEN];
        let mut m = [0.0f32; BLOCK_LEN];
        clips.mix(&mut v, &mut m);
    }
    assert_eq!(
        clips.active_count(),
        0,
        "clips must finish fading out within 30 ms"
    );
}

#[test]
fn a3_stereo_loopback_preserves_lr_and_crash_guard_restores_volume() {
    let mut lb = RecordingLoopback::from_stereo_interleaved(&[0.75, -0.25, 0.5, -0.5]);
    let mut out = [0.0f32; 4];
    assert_eq!(lb.read_stereo_48k(&mut out), 4);
    assert_eq!(out[0], 0.75); // Left
    assert_eq!(out[1], -0.25); // Right
    assert_eq!(out[2], 0.5);
    assert_eq!(out[3], -0.5);

    let dir = std::env::temp_dir().join("yfph_a3_mute_restore_test");
    let _ = std::fs::remove_dir_all(&dir);
    let guard = SpeakerMuteGuard::new(&dir);
    guard.record_before_mute(0.64, false).expect("record");
    // Simulate engine crash & fresh startup reading pending restore:
    let guard_after_crash = SpeakerMuteGuard::new(&dir);
    let restored = guard_after_crash
        .take_pending_restore()
        .expect("must restore after crash");
    assert!((restored.0 - 0.64).abs() < 1e-6);
    assert!(!restored.1);
    assert!(guard_after_crash.take_pending_restore().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a4_mixer_parses_streams_rate_limits_20hz_and_mixes_guest_mic() {
    let sample = r#"
Sink Input #42
	Mute: no
	Volume: front-left: 52428 /  80% / -5.81 dB,   front-right: 52428 /  80% / -5.81 dB
	Properties:
		application.name = "Firefox"
Sink Input #43
	Mute: yes
	Volume: front-left: 19660 /  30% / -31.37 dB
	Properties:
		application.name = "Spotify"
"#;
    let apps = parse_pactl_sink_inputs(sample);
    assert_eq!(apps.len(), 2);
    assert_eq!(apps[0].name, "Firefox");
    assert!((apps[0].volume - 0.80).abs() < 0.01);
    assert!(!apps[0].muted);
    assert_eq!(apps[1].name, "Spotify");
    assert!(apps[1].muted);

    // Rate limiter caps rapid drags to <= 20/sec across 1 second.
    let mut rl = MixerRateLimiter::new();
    let t0 = Instant::now();
    let mut allowed = 0;
    for i in 0..100u64 {
        if rl.allow(t0 + Duration::from_millis(i * 10)) {
            allowed += 1;
        }
    }
    assert!(allowed <= 20, "expected <= 20 updates/sec, got {allowed}");

    let mut mixed = [0.0f32; 4];
    mix_guest_mic(&[0.8; 4], 1.0, &[0.8; 4], 1.0, &mut mixed);
    assert!(mixed.iter().all(|&x| x <= 0.98));
}

#[test]
fn v1_director_fixed_size_vanishing_source_and_autocut_rules() {
    let t0 = Instant::now();
    let mut dir = Director::new(Size {
        width: 1280,
        height: 720,
    });
    dir.set_sources(vec!["cam1".into(), "cam2".into()], t0);
    dir.feed_frame("cam1", Frame::new_blank(1920, 1080, 1));
    dir.feed_frame("cam2", Frame::new_blank(640, 480, 2));
    dir.set_pip(Some(Pip {
        source: "cam2".into(),
        corner: PipCorner::BottomRight,
        scale: 0.25,
    }));

    let f = dir.frame(t0);
    assert_eq!((f.width, f.height), (1280, 720));

    // Auto-cut: two people talking equally loudly at once MUST NOT switch cameras.
    dir.set_auto(true);
    for step in 0..20u64 {
        let now = t0 + Duration::from_millis(step * 100);
        dir.feed_level("cam1", 0.50, now);
        dir.feed_level("cam2", 0.52, now);
    }
    assert_eq!(
        dir.active_source(),
        Some("cam1"),
        "simultaneous speakers must not trigger auto-cut"
    );

    // Clear single speaker (cam2) for 1.3s cuts to cam2.
    let t1 = t0 + Duration::from_secs(3);
    dir.feed_level("cam1", 0.01, t1);
    dir.feed_level("cam2", 0.60, t1);
    dir.feed_level("cam2", 0.60, t1 + Duration::from_millis(1300));
    assert_eq!(dir.active_source(), Some("cam2"));

    // Vanishing active source cuts cleanly to remaining source and keeps fixed size.
    dir.set_sources(vec!["cam1".into()], t1 + Duration::from_secs(2));
    assert_eq!(dir.active_source(), Some("cam1"));
    let f2 = dir.frame(t1 + Duration::from_secs(2));
    assert_eq!((f2.width, f2.height), (1280, 720));
}

#[test]
fn v3_windows_build_selector_chooses_directshow_for_win10_and_mf_for_win11() {
    assert_eq!(
        select_windows_vcam_kind(19045),
        WindowsVCamKind::Win10DirectShow
    );
    assert_eq!(
        select_windows_vcam_kind(22000),
        WindowsVCamKind::Win11MediaFoundation
    );
    assert_eq!(
        select_windows_vcam_kind(26100),
        WindowsVCamKind::Win11MediaFoundation
    );
}

#[test]
fn v4_tracker_neutral_face_vmc_osc_packets_and_broken_vrm_rejection() {
    let mut tracker = Tracker::new();
    let neutral = Frame::new_blank(160, 90, 1);
    let pose = tracker.feed(&neutral);
    let shapes = pose.face.expect("face blendshapes");
    assert!(
        shapes.iter().all(|&v| v < 0.1),
        "neutral face must keep all blendshape values < 0.1"
    );

    let mut smiling_shapes = [0.0f32; 52];
    smiling_shapes[43] = 0.85; // mouthSmileLeft
    let pkts = build_vmc_packets(&Pose {
        face: Some(smiling_shapes),
        head: HeadPose::default(),
        hands_detected: true,
        body_detected: false,
    });
    assert!(pkts.len() >= 3);
    // Verify 4-byte OSC alignment and official VMC addresses.
    for p in &pkts {
        assert!(p.len().is_multiple_of(4));
    }
    assert!(pkts[0].starts_with(b"/VMC/Ext/Bone/Pos\0"));
    assert!(pkts[1].starts_with(b"/VMC/Ext/Blend/Val\0"));
    assert!(pkts.last().unwrap().starts_with(b"/VMC/Ext/Blend/Apply\0"));

    // Broken VRM file gives plain error message.
    let err = validate_vrm_bytes(b"corrupt vrm data").expect_err("broken VRM must fail");
    assert!(err.contains("VRM"));
}

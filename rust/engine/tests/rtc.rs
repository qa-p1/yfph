//! Tests for Group M (M3 Streams, M4 Framing/VCam, M5 CameraLook Fx, M6 VoiceChain/DriftBuffer,
//! and M7 PreviewEncoder).

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use yfph_core::message::Message;
use yfph_engine::media::codec::VideoContent;
use yfph_engine::media::framing::{fit_i420, place, reconnecting_still, Size};
use yfph_engine::media::fx::follow::FaceFollower;
use yfph_engine::media::peer::PeerOptions;
use yfph_engine::media::preview::{PreviewEncoder, MAX_PREVIEW_WIDTH};
use yfph_engine::media::rtc::{
    Frame, Handlers, Receiver, SendPlan, Sender, SoundSender, StreamState,
};
use yfph_engine::media::voice::{
    DriftBuffer, MicMode, MicSettings, VoiceChain, BLOCK_LEN, SAMPLE_RATE,
};
use yfph_engine::vcam::{RecordingCam, VCam};
use yfph_engine::vmic::{RecordingMic, VMic};

/// Runs the set-up messages between two ends on this machine, as the encrypted link would.
struct Wire {
    tx: tokio::sync::mpsc::Sender<Message>,
    rx: tokio::sync::mpsc::Receiver<Message>,
}

fn wire() -> Wire {
    let (tx, rx) = tokio::sync::mpsc::channel(256);
    Wire { tx, rx }
}

fn here() -> PeerOptions {
    PeerOptions {
        loopback: true,
        cable: None,
    }
}

async fn connect(
    stream: &str,
    plan: SendPlan,
    phone: Handlers,
    pc: Handlers,
) -> (Arc<Sender>, Arc<Receiver>) {
    let mut from_sender = wire();
    let mut from_receiver = wire();
    let sender = Arc::new(
        Sender::start(stream, plan, from_sender.tx.clone(), here(), phone)
            .await
            .expect("sender"),
    );
    let Some(Message::RtcOffer { sdp, .. }) = from_sender.rx.recv().await else {
        panic!("the sender makes the offer");
    };
    let receiver = Arc::new(
        Receiver::start(stream, &sdp, from_receiver.tx.clone(), here(), pc)
            .await
            .expect("receiver"),
    );
    let s = Arc::downgrade(&sender);
    tokio::spawn(async move {
        while let Some(m) = from_receiver.rx.recv().await {
            let Some(s) = s.upgrade() else { return };
            s.on_message(m);
        }
    });
    let r = Arc::downgrade(&receiver);
    tokio::spawn(async move {
        while let Some(m) = from_sender.rx.recv().await {
            let Some(r) = r.upgrade() else { return };
            r.on_message(m);
        }
    });
    (sender, receiver)
}

fn grey(w: u32, h: u32, level: u8) -> Arc<Frame> {
    let mut f = Frame::new_blank(w, h, 0);
    f.y.fill(level);
    // Something that moves, so that the encoder has work.
    for x in 0..64 {
        f.y[x + (usize::from(level) % 40) * w as usize] = 235;
    }
    Arc::new(f)
}

async fn until(what: &str, secs: u64, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while !ok() {
        assert!(Instant::now() < end, "still waiting for: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn m3_real_pictures_cross_the_network_and_the_newest_wins() {
    let plan = SendPlan {
        video: Some((VideoContent::Camera, 30)),
        sound: false,
        data: false,
        most_bits: 10_000_000,
    };
    let (sender, receiver) = connect("cam", plan, Handlers::default(), Handlers::default()).await;
    let video = receiver.video();
    let mut level = 40u8;
    let mut seen = Vec::new();
    let end = Instant::now() + Duration::from_secs(45);
    while seen.len() < 30 && Instant::now() < end {
        level = if level > 200 { 40 } else { level + 4 };
        sender
            .video
            .as_ref()
            .expect("video")
            .push(grey(1280, 720, level));
        tokio::time::sleep(Duration::from_millis(33)).await;
        if let Some(shot) = video.borrow().as_ref() {
            assert_eq!((shot.frame.width, shot.frame.height), (1280, 720));
            let mid = shot.frame.y[720 / 2 * 1280 + 640];
            if seen.last() != Some(&mid) {
                seen.push(mid);
            }
            // A slow reader gets the newest picture, at most a few steps old.
            let age = i32::from(level) - i32::from(mid);
            assert!((-170..=60).contains(&age), "sent {level}, got {mid}");
        }
    }
    assert!(seen.len() >= 30, "only {} different pictures", seen.len());
    let stats = receiver.stats();
    assert_eq!(stats.codec, "H264");
    assert!(stats.frames >= 30);
    assert!(stats.delay_ms < 60.0, "decoding took {} ms", stats.delay_ms);
}

#[tokio::test(flavor = "multi_thread")]
async fn m3_real_sound_and_data_cross_the_network() {
    let heard = Arc::new(Mutex::new(Vec::<f32>::new()));
    let bytes = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let (h, b) = (Arc::clone(&heard), Arc::clone(&bytes));
    let pc = Handlers {
        sound: Some(Box::new(move |s| h.lock().unwrap().extend_from_slice(s))),
        stereo: false,
        data: Some(Box::new(move |d| b.lock().unwrap().push(d.to_vec()))),
        state: None,
    };
    let plan = SendPlan {
        video: None,
        sound: true,
        data: true,
        most_bits: 0,
    };
    let (sender, _receiver) = connect("mic", plan, Handlers::default(), pc).await;
    let mut out = SoundSender::new(Arc::clone(&sender.peer), 96_000).expect("opus");
    let mut n = 0u64;
    let end = Instant::now() + Duration::from_secs(45);
    // The channel for data opens a moment after the sound.
    while (heard.lock().unwrap().len() < 48_000 || bytes.lock().unwrap().is_empty())
        && Instant::now() < end
    {
        let block: Vec<f32> = (0..480)
            .flat_map(|i| {
                let t = (n + i) as f32 / 48_000.0;
                let v = (t * 440.0 * std::f32::consts::TAU).sin() * 0.5;
                [v, v]
            })
            .collect();
        n += 480;
        out.push(&block).expect("push");
        sender.peer.send_data(vec![7; 20]);
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let pcm = heard.lock().unwrap().clone();
    assert!(pcm.len() >= 48_000, "only {} samples", pcm.len());
    // The tone is still 440 Hz: 880 zero crossings a second.
    let tail = &pcm[pcm.len() - 24_000..];
    let crossings = tail
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    assert!(
        (430..=450).contains(&crossings),
        "{crossings} crossings in half a second"
    );
    assert!(bytes.lock().unwrap().iter().any(|d| d == &vec![7; 20]));
}

#[tokio::test(flavor = "multi_thread")]
async fn m3_closing_one_end_closes_the_other_and_frees_it() {
    for _ in 0..5 {
        let state = Arc::new(Mutex::new(StreamState::Connecting));
        let s = Arc::clone(&state);
        let pc = Handlers {
            state: Some(Box::new(move |x| *s.lock().unwrap() = x)),
            ..Default::default()
        };
        let plan = SendPlan {
            video: None,
            sound: false,
            data: true,
            most_bits: 0,
        };
        let (sender, receiver) = connect("pad", plan, Handlers::default(), pc).await;
        until("live", 10, || *state.lock().unwrap() == StreamState::Live).await;
        drop(sender);
        until("closed", 10, || {
            *state.lock().unwrap() == StreamState::Closed
        })
        .await;
        drop(receiver);
    }
}

#[tokio::test]
async fn m3_a_broken_offer_is_refused() {
    let w = wire();
    let r = Receiver::start("cam", "not sdp", w.tx, here(), Handlers::default()).await;
    assert!(r.is_err());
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
    for _ in 0..10 {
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

/// The first words of the encryption mostly come before the way is open. Dropped, they come again after a second.
#[tokio::test(flavor = "multi_thread")]
async fn a_connection_does_not_wait_for_a_second_hello() {
    let mut took = Vec::new();
    for _ in 0..9 {
        let here = Arc::new(AtomicBool::new(false));
        let h = Arc::clone(&here);
        let pc = Handlers {
            data: Some(Box::new(move |_| h.store(true, Ordering::Relaxed))),
            ..Default::default()
        };
        let plan = SendPlan {
            video: None,
            sound: false,
            data: true,
            most_bits: 0,
        };
        let begun = Instant::now();
        let (sender, _receiver) = connect("pad", plan, Handlers::default(), pc).await;
        until("data", 45, || {
            sender.peer.send_data(vec![1]);
            here.load(Ordering::Relaxed)
        })
        .await;
        took.push(begun.elapsed());
    }
    took.sort();
    assert!(took[4] < Duration::from_millis(500), "{took:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn zz_overload() {
    let plan = SendPlan { video: Some((VideoContent::Camera, 30)), sound: true, data: false, most_bits: 8_000_000 };
    let (sender, receiver) = connect("watch", plan, Handlers::default(), Handlers::default()).await;
    let begun = Instant::now();
    for _ in 0..1000 {
        std::thread::spawn(move || { let mut x = 1u64; while begun.elapsed() < Duration::from_secs(8) { for _ in 0..100_000 { x = std::hint::black_box(x.wrapping_mul(3)); } } });
    }
    let video = receiver.video();
    let mut level = 0u8;
    let mut last = Instant::now();
    let mut sound = SoundSender::new(Arc::clone(&sender.peer), 64_000).unwrap();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(10));
        let mut n = 0u64;
        loop {
            tick.tick().await;
            let block: Vec<f32> = (0..480).flat_map(|i| { let v = ((n * 480 + i) as f32 * 0.03).sin() * 0.3; [v, v] }).collect();
            let _ = sound.push(&block);
            n += 1;
        }
    });
    while begun.elapsed() < Duration::from_secs(25) {
        level = level.wrapping_add(5);
        sender.video.as_ref().unwrap().push(grey(1280, 720, level.clamp(40, 200)));
        tokio::time::sleep(Duration::from_millis(33)).await;
        if last.elapsed() > Duration::from_secs(1) {
            last = Instant::now();
            println!("{:5} age {:?} {:?}", begun.elapsed().as_millis(), video.borrow().as_ref().map(|s| s.at.elapsed().as_millis()), receiver.stats());
        }
    }
}

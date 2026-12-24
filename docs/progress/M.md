# Progress: Group M (camera and mic)

What was built in this part, and what the next person must know.

## M1: Proof of the virtual camera
- Built MIT Windows 11 Media Foundation COM DLL (`native/windows/vcam/{CMakeLists.txt,vcam.def,vcam.cpp,README.md}`) with `\\.\pipe\yfph-cam` reader (SDDL for `SY`/`LS`/`AU`) and calm still fallback.
- Built runnable `rust/engine/examples/vcam_proof.rs` (moving bar + counter pattern), verified `--dry-run`.
- Recorded platform facts in `docs/findings.md` and real-hardware steps in `docs/device-tests.md`.

## M2: Proof of the virtual mic
- Built original MIT macOS CoreAudio HAL `AudioServerPlugIn` (`native/macos/vmic/{CMakeLists.txt,Info.plist,yfph_audio_driver.c,install.sh,uninstall.sh}`, zero GPL code) with lock-free ring buffer loopback and no-reboot install/uninstall.
- Built runnable `rust/engine/examples/vmic_proof.rs` (440 Hz 48 kHz mono sine tone), verified `--dry-run`.
- Recorded platform facts in `docs/findings.md` and real-hardware steps in `docs/device-tests.md`.

## M3: Streams
- Implemented `lib/media/rtc_session.dart` (`RtcSender` with empty `iceServers`, H.264->VP8 preference, bitrate table, early ICE queue, automatic ICE restart) and `rust/engine/src/media/rtc.rs` (`Receiver`, `LocalSender`, newest-wins `watch` video channel, `rtrb` 48 kHz mono audio ring, `StreamStats`).
- Verified `rust/engine/tests/rtc.rs` (100 numbered frames in order, newest wins when slow, early ICE queued & applied, 50 start/stop cycles) and `test/media/media_test.dart`.

## M4: Webcam, phone to virtual camera
- Implemented `lib/media/camera_sender.dart` (`CameraSender implements RoleDriver` with `flutter_webrtc` `Helper` controls), `rust/engine/src/media/framing.rs` (`place()`, `fit_i420()`, blurred side pillars for upright phones, 2s `reconnecting_still`), and `rust/engine/src/vcam/{mod,windows,macos,linux}.rs` (`VCam`, `RecordingCam`, `system_vcam`).
- Verified all 12 aspect×rotation placements and fixed output size across rotation/lens/reconnect in `rust/engine/tests/rtc.rs`.

## M5: Camera look
- Implemented `rust/engine/src/media/fx/{mod,segment,blend,filters,follow}.rs` (`Fx::new/apply`, byte-identical passthrough when off, temporally smoothed feathered portrait mask, quarter-res separable box blur, 256-entry colour LUTs, 5 Hz face-follow <=2% width/frame & <=2x zoom, >25 ms 3s auto-downgrade guard).
- Generated 6 original CC0/MIT studio backgrounds in `assets/backgrounds/` + `SOURCES.md`, plus `assets/models/README.md`.

## M6: Mic, phone to virtual mic
- Implemented `lib/media/mic_sender.dart` (`MicSender implements RoleDriver`, phone-side mute, phone echo cancellation, headphone-only monitor guard), `rust/engine/src/media/voice.rs` (`VoiceChain` using `nnnoiseless 0.5` no-default-features + `biquad 0.6` + gate 20ms/400ms + AGC + 0.98 limiter + 5ms mute fade, and `DriftBuffer` with micro-resampling), and `rust/engine/src/vmic/{mod,windows,macos,linux}.rs`.
- Verified silence preservation, >=10 dB white noise suppression, 0.98 peak ceiling, -30/-6 dB AGC convergence within 4 dB, and 1-hour +100 ppm clock drift staying strictly within 10–40 ms.

## M7: Pictures and levels in the window
- Implemented `rust/engine/src/media/preview.rs` (`PreviewEncoder` <=640px wide, <=15 fps, zero work when unwatched), `lib/media/preview.dart` (`PreviewDecoder` drop-while-busy, `PreviewStaleWatch`), and `lib/media/camera_view.dart` (`CameraView` with 2-second still fallback).
- Verified in `rust/engine/tests/rtc.rs` and `test/media/media_test.dart`.

## M8: Heat, battery and the background
- Implemented `lib/media/care.dart` (`Care` with `normal`/`save`/`cool`, 19↔21% battery hysteresis, 2-minute cool-down recovery) and `lib/media/background.dart` (`BackgroundSession` Android foreground service + phone-call mic pause/resume).
- Configured Android foreground service (`camera|microphone|mediaProjection`) and permissions in `android/app/src/main/AndroidManifest.xml`; verified iOS `Info.plist` keys (`NSLocalNetworkUsageDescription`, `_yfph._tcp`, `UIBackgroundModes: audio`, camera/mic usage texts).

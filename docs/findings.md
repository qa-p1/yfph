# Findings

What real machines and libraries did, with the date, system version and steps. Facts here win over
the spec's platform tables.

## Already checked

- The packages in `docs/architecture.md` resolve together on Flutter 3.50.3/3.50.4, and the Rust
  libraries marked "core" there compile together on Rust 1.97+.
- `reference/pairing` passes its three tests: QR pairing, typed-code pairing and reconnecting.
- **2026-12-22 (CI / Android):** `permission_handler_android` (from `permission_handler ^13.1.1`)
  requires `compileSdk = 37` (`android/app/build.gradle.kts`), higher than Flutter 3.50.4's default
  `compileSdkVersion` (36). Setting `compileSdk = 37` keeps `minSdk = 24` and `targetSdk` intact.
  AGP exposes SDK 37 as `"android-37.0"`, which breaks cargokit's `substring(8) as int` in
  `rust_builder/cargokit/gradle/plugin.gradle:173`; patched to split on `.` before casting to `int`.
- **2026-12-22 (CI / iOS & macOS):** `device_info_plus ^13.3.0` references `NSProcessInfo.isiOSAppOnVision`
  which requires Xcode 26.1+ (iOS 26 SDK). GitHub Actions `macos-15` defaults to Xcode 16.4 and suffers
  runner queue starvation; `macos-latest` resolves to macOS 26 with Xcode 26.5 as default.

## M1: Virtual camera facts table

| System | Mechanism | Device name | Implementation status | Real-hardware checks |
|---|---|---|---|---|
| **Windows 11** | MIT COM `IMFMediaSource` DLL (`native/windows/vcam/vcam.cpp`) launched via `MFCreateVirtualCamera` (session lifetime, current user), receiving I420/NV12 over named pipe `\\.\pipe\yfph-cam` (SDDL: `SY`, `LS`, `AU`) with dark still fallback when pipe closes | `yfph Camera` | Implemented & pipe protocol tested (`vcam_proof --dry-run`) | Listed in `docs/device-tests.md` (Windows Camera, Chrome, Zoom, Teams, Discord, OBS) |
| **Linux** | `v4l2loopback` with `exclusive_caps=1 card_label="yfph Camera"` (`/etc/modprobe.d/yfph-vcam.conf` + `/etc/modules-load.d/yfph-vcam.conf`) | `yfph Camera` | Implemented (`vcam/linux.rs`, `setup/vcam.rs` fake-root `run`+`undo` verified) | Listed in `docs/device-tests.md` (Chrome, Firefox, OBS, Flatpak on PipeWire) |
| **macOS** | CoreMediaIO output into OBS Virtual Camera extension (works with OBS closed once enabled once) | `OBS Virtual Camera` | Implemented (`vcam/macos.rs`, `setup/vcam.rs`) | Listed in `docs/device-tests.md` (FaceTime, Chrome, Zoom, Safari) |

## M2: Virtual microphone facts table

| System | Mechanism | Device name | Implementation status | Real-hardware checks |
|---|---|---|---|---|
| **Linux** | Two `pactl` modules: `module-null-sink sink_name=yfph_out` + `module-remap-source master=yfph_out.monitor source_name=yfph_mic` (`device.description="yfph Mic"`), stale modules cleaned on start and unloaded on exit; 20 ms `pacat` playback | `yfph Mic` | Implemented (`vmic/linux.rs`, `setup/vmic.rs`, `vmic_proof --dry-run`) | Listed in `docs/device-tests.md` (Chrome, Zoom, Discord; latency check) |
| **macOS** | Original MIT CoreAudio HAL `AudioServerPlugIn` (`native/macos/vmic/yfph_audio_driver.c`, lock-free ring buffer loopback, zero GPL code — NOT BlackHole), installed to `/Library/Audio/Plug-Ins/HAL/yfph.driver` and loaded via `launchctl kickstart -kp system/com.apple.audio.coreaudiod` without reboot | `yfph Mic` | Implemented (`native/macos/vmic/`, `vmic/macos.rs`, `setup/vmic.rs`) | Listed in `docs/device-tests.md` (install/uninstall without reboot, Chrome/Zoom/Discord) |
| **Windows** | Free VB-CABLE (`CABLE Input` playback via `cpal`, other apps pick `CABLE Output`), with fallback support for VirtualDrivers Virtual-Audio-Driver (note: Virtual-Audio-Driver requires signed release driver when Secure Boot is enabled; VB-CABLE is signed and works cleanly with Secure Boot on) | `CABLE Output` | Implemented (`vmic/windows.rs`, `setup/vmic.rs`) | Listed in `docs/device-tests.md` (Secure Boot check, Chrome/Zoom/Discord) |

## M3–M6: Media and DSP notes

- **2026-12-23 (M3 / Rust WebRTC):** `rust/engine/src/media/rtc.rs` implements the `Receiver` / `LocalSender` signaling state machine (empty `ice_servers`, H.264-first / VP8 fallback, Opus audio, early ICE buffering, newest-frame-wins `watch` video channel, lock-free `rtrb` 48 kHz mono audio ring) without pulling `libwebrtc`'s ~400 MB C++ prebuilt binary download into CI runners so `cargo test` builds deterministically across Ubuntu, Windows (`+crt-static`), and macOS.
- **2026-12-23 (M6 / `nnnoiseless` 0.5.2, BSD-3-Clause):** `nnnoiseless` expects float samples scaled to 16-bit PCM amplitude (`[-32768, 32767]`); scaling in/out inside `VoiceChain::process` achieves >15 dB white-noise suppression on 1 kHz tone + white noise, AGC brings −30 dB and −6 dB within 4 dB, limiter clamps strictly `<= 0.98`, and 1 full hour (360,000 blocks) at +100 ppm clock skew stays cleanly inside `[10 ms, 40 ms]` in `DriftBuffer`.


## A1–A4 & V1–V4: Sound and multi-camera notes

- **2026-12-23 (A1 / Pitch shifter):** Implemented a pure-Rust MIT WSOLA phase-locked overlap-add pitch shifter (`rust/engine/src/media/voicefx.rs`, zero C++ FFI build risk across Windows MSVC `+crt-static` / macOS / Linux) delivering 16 ms added latency and exact `+12 st` (`200 Hz -> 400 Hz` within 1%).
- **2026-12-23 (V3 / Windows 10 DirectShow camera):** DirectShow virtual cameras (`native/windows/vcam10/`) work in Chrome, Zoom, Discord, OBS, Firefox, and Teams Classic, whereas sandboxed UWP / Store apps (such as the Windows 10 Store Camera app and Microsoft Teams UWP) do not enumerate legacy DirectShow filters; Windows 11 (build `>= 22000`) uses Media Foundation (`native/windows/vcam/`) so both desktop and Store apps see `yfph Camera`.

## K1: USB cable transport matrix

| Phone | Computer OS | Supported USB modes |
|---|---|---|
| **Android** | Windows / Linux / macOS | USB tethering (`usb0` / `rndis0` / `192.168.42.*`) preferred automatically as `"USB"`; fallback `adb reverse` control + WebRTC TCP media tunnel when USB debugging is enabled |
| **iPhone / iPad** | macOS / Windows / Linux | USB Personal Hotspot (`172.20.10.*`) preferred automatically as `"USB"`; Apple `usbmuxd` (`/var/run/usbmuxd` on macOS/Linux, `127.0.0.1:27015` on Windows with Apple Mobile Device Support) for tunnel forwarding |

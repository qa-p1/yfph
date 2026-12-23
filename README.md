<img src="assets/icon/icon.png" width="96" alt="yfph icon">

# yfph

**Your phone is the hardware your PC is missing.** Webcam, mic, touchpad, keyboard, control deck,
gamepad, second screen and more. Free, private, no account.

Android, iOS, Windows, macOS and Linux. MIT licence.

## Project principles

- **Free & MIT:** No paid services, accounts, developer lock-in, or GPL dependencies.
- **Private & local:** Talks only to paired devices on your local network or USB/Bluetooth — zero analytics, ads, or crash uploads.
- **Never silent:** Active camera, mic, or screen sharing is always visible on both devices with one-tap stop.
- **Not in scope:** File transfer, clipboard sync, notes, and chat are intentionally excluded.

## Current status

> **50 of 72** plan tasks completed (`docs/plan.md`), **37 of 54** app screens implemented (`lib/app/router.dart`), plus Rust/Android WIP committed for Groups **D** and **P**.

| Group | Scope | Status | Progress log |
|---|---|---|---|
| **F** (F1–F4) | Project skeleton, `yf_kit` design system, router, `FakeCore`, CI workflows | Done | [docs/progress/F.md](docs/progress/F.md) |
| **L** (L1–L5) | Noise/SPAKE2 pairing (QR & 6-digit), mDNS discovery, auto-reconnect, Rust engine & FFI/IPC bridge | Done | [docs/progress/L.md](docs/progress/L.md) |
| **C** (C1–C5) | Cross-platform pointer/keys, Unicode typing, touchpad gestures, front-app/shortcuts/setup, deck, presets & slides | Done | [docs/progress/C.md](docs/progress/C.md) |
| **M** (M1–M8) | Virtual camera (Win11 COM DLL, Linux `v4l2loopback`, macOS OBS Virtual Camera), virtual mic (Linux PulseAudio/PipeWire, MIT macOS CoreAudio HAL driver, Windows VB-CABLE), WebRTC signaling, framing, CameraLook Fx, VoiceChain DSP, live preview, battery/thermal care & Android foreground service | Done | [docs/progress/M.md](docs/progress/M.md) |
| **S** (S1–S13) | Core phone & desktop UI screens (Main, Pair, Home, Roles, Devices, Camera, CameraLook, Mic, Touchpad, Keyboard, Deck, DeckEdit, Slides, Presets, PresetEdit, Meeting, Settings/Backup/Help, PCPair, Tray/Shell, PCHome, PCCameras, PCSound, PCDeck, PCInput, PCSettings) | Done | [docs/progress/S.md](docs/progress/S.md) |
| **A** (A1–A4) | Voice changer (pure-Rust WSOLA + 12 voices), soundboard, PC↔phone stereo loopback, per-app mixer & guest mic | Done | [docs/progress/A.md](docs/progress/A.md) |
| **V** (V1–V4) | Multi-camera director (PiP, fade, auto-cut), teleprompter, Windows 10 DirectShow virtual camera filter, tracking & VMC OSC avatar | Done | [docs/progress/V.md](docs/progress/V.md) |
| **G** (G1–G4) | Virtual gamepad (ViGEmBus/`uinput`/keymap + rumble), tilt/wheel & 6 JSON layouts with QR share, air mouse/overlay/PowerPoint & Keynote slides, Party mode local WebSocket server & browser controller | Done | [docs/progress/G.md](docs/progress/G.md) |
| **K** (K1–K4) | USB tethering/ADB/`usbmuxd` failover, Android 9+ Bluetooth HID no-install mode, jog wheel, PC stats, WoL/cancellable power/walk-away lock, `yfph-engine` CLI | Done | [docs/progress/K.md](docs/progress/K.md) |
| **D** (D1–D6) | Virtual monitors, screen capture/sender, pen tablet injection, video wall & class share browser view | WIP (Rust + web viewer committed; Flutter screens pending) | [docs/progress/D.md](docs/progress/D.md) |
| **P** (P1–P3) | Android phone screen/notifications bridges & multi-PC edge handoff | WIP (Rust + Kotlin bridges committed; Flutter screens & manifest pending) | [docs/progress/P.md](docs/progress/P.md) |
| **W** (W1–W3) | Watch (motion/sound monitor), Scan (document camera/PDF), Shoot (time-lapse/stop motion) | Not started | — |
| **T** (T1–T3) | Offline dictation/captions/translation, MIDI pads/piano/DJ, synced multi-phone speakers | Not started | — |
| **X** (X1) | Easy control (head pointer, switch scanning, tremor filter) | Not started | — |
| **U** (U1–U3) | Automations, sandboxed Lua plugins (`mlua`), TV remote | Not started | — |
| **R** (R1–R3) | 60 s chaos soak test, speed/size benchmarks, desktop installers, site, `CHANGELOG.md`, `v1.0.0` release | Not started | — |

## Repository layout

- `lib/` — Flutter app (`app/`, `core/`, `media/`, `ui/`, `phone/`, `desk/`) using Riverpod 3 (no codegen) and `go_router`
- `packages/yf_kit/` — Locked design system tokens, themes, icons, and reusable UI components
- `rust/` — Rust workspace:
  - `rust/core/` — Protocol, Noise/SPAKE2 crypto, pairing, reconnect, shared state/models
  - `rust/bridge/` — Flutter↔Rust FFI bridge (`flutter_rust_bridge`)
  - `rust/engine/` — Desktop daemon (`yfph-engine`), media/DSP, virtual drivers, input/gamepad/pen injection, Party server, CLI
- `native/` — Native C/C++ virtual drivers (MIT):
  - `native/windows/vcam/` — Windows 11 Media Foundation virtual camera COM DLL
  - `native/windows/vcam10/` — Windows 10 DirectShow virtual camera filter
  - `native/macos/vmic/` — Original MIT macOS CoreAudio HAL `AudioServerPlugIn`
- `android/app/src/main/kotlin/io/github/qap1/yfph/` — Android Bluetooth HID, Accessibility, and NotificationListener bridges
- `web/` — Zero-framework browser UIs (`web/party/` for Party mode, `web/view/` for class share)
- `assets/` — Icons, shortcuts, deck/preset/voice/layout JSONs, studio backgrounds, built-in sound clips
- `docs/` — Specification, architecture, design, plan, findings, real-device test checklist, and per-group progress logs

## Running & checking locally

Run the Flutter app without a second device using `FakeCore`:

```sh
YFPH_FAKE=1 flutter run
```

Useful environment variables:

- `YFPH_ENGINE=/path/to/yfph-engine` — override the bundled Rust engine binary
- `YFPH_DIR=/some/folder` — isolate app data so multiple instances can run on one machine

Verification suite (run before every commit):

```sh
dart format --set-exit-if-changed lib test tool
dart run tool/check_imports.dart
flutter analyze
flutter test
dart run packages/yf_kit/tool/kit.dart check
cargo fmt --manifest-path rust/Cargo.toml --all --check
cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml
```

## Documentation

- [AGENTS.md](AGENTS.md) — Rules, coding standards, and commit checklist
- [docs/spec.md](docs/spec.md) — Feature specification
- [docs/architecture.md](docs/architecture.md) — Technical architecture and dependency list
- [docs/design.md](docs/design.md) — Visual design system and screen rules
- [docs/plan.md](docs/plan.md) — Full ordered task checklist (F1 → R3)
- [docs/findings.md](docs/findings.md) — Real-platform findings, extra dependency licences, and CI observations
- [docs/device-tests.md](docs/device-tests.md) — Step-by-step checks requiring real hardware
- [docs/progress/](docs/progress/) — Per-group implementation notes

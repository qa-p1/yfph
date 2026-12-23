<img src="assets/icon/icon.png" width="96" alt="yfph icon">

# yfph

**Your phone is the hardware your computer is missing.** Webcam, mic, touchpad, keyboard, control deck, controller,
second screen and more, several at once. Free, private, no account.

Android, iOS, Windows, macOS and Linux. MIT licence.

## Get it

Take the file for your device from the [newest release](https://github.com/qa-p1/yfph/releases/latest), once for the
computer and once for the phone. The computer shows a code, and the phone scans it. How to install it on each system is
written there.

## What it is, and what it is not

- **Free:** no paid services, no accounts, no ads, nothing under the GPL inside.
- **Private:** devices that you pair talk to each other directly and encrypted, over your network or a cable. Only a download that you
  start goes to the internet.
- **Never silent:** a camera, a microphone or a shared screen that is on shows on both devices, and one tap stops it.
- **Not its job:** sending files, sharing the clipboard, notes and chat.

## From a terminal

```sh
yfph start webcam          # and: yfph stop webcam
yfph preset "Meeting"
yfph mute --toggle
yfph deck "Mute mic"
yfph status --json
yfph check                 # what of this computer is ready
```

It ends with 0 when it is done, 1 when not, 2 for wrong words and 3 when yfph is not running.

## Where things are

- `lib/`: the Flutter app. `app/`, `core/`, `ui/`, `media/`, and the pages in `phone/` and `desk/`.
- `packages/yf_kit/`: the design that all YF apps share. It is not changed here.
- `packages/flutter_webrtc/`: the WebRTC of phones, with a few additions.
- `rust/core`: messages, pairing, encryption and the link. `rust/bridge` brings it into the phone app.
- `rust/engine`: `yfph-engine`, the program on the computer that does the work and is the command line. `rust/screen` gets pictures from
  Wayland.
- `native/`: the camera for Windows and the microphone for macOS.
- `web/`: the pages for party guests and a class. `site/`: the page that the code opens.
- `docs/`: [what it does](docs/spec.md), [how it is built](docs/architecture.md), [design](docs/design.md), [plan](docs/plan.md),
  [what was found out](docs/findings.md) and [what needs a real device](docs/device-tests.md).

## Build it

Flutter 3.50 and Rust 1.97. Linux needs the packages in `.github/workflows/build.yml`, and every computer CMake and Clang.

```sh
flutter build linux          # or: windows, macos
dart run tool/engine.dart build
```

`YFPH_FAKE=1 flutter run` shows every page with made-up devices. `YFPH_DIR=/some/folder` keeps a second yfph apart, and
`YFPH_ENGINE=/path/to/yfph-engine` uses another engine.

## Before a commit

```sh
dart format --set-exit-if-changed lib test tool
dart run tool/check_imports.dart
flutter analyze
flutter test
cargo fmt --manifest-path rust/Cargo.toml --all --check
cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml
```

The rules are in [AGENTS.md](AGENTS.md).

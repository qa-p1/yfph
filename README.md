<img src="assets/icon/icon.png" width="96" alt="yfph icon">

# yfph

**Your phone is the hardware your computer is missing.** Turn it into the webcam, microphone, touchpad, keyboard, controller, control deck or second screen of your computer, several at once.

Free, open source, no account, no ads. Android, iPhone and iPad, Windows, Mac and Linux.

## What it does

- **Camera and mic:** your phone's camera and microphone in Zoom, Discord, OBS and every other app, with looks, blur, noise removal, voices and a soundboard.
- **Control:** touchpad, keyboard, a control deck with your own buttons, slides with a laser, jog wheel and TV remote.
- **Play:** game controller, steering wheel and your own layouts. Friends join a party with their browser.
- **Screens:** second screen, the computer's screen on the phone, a pen tablet and a video wall.
- **Sound:** the computer's sound on your phone, also on several phones at the same moment.
- **Words:** dictate, captions and translate, worked out on your own computer.
- **More:** Watch for a pet, a baby or your home, a document camera, time-lapse, avatars, music pads, automations and plugins.
- **Never silent:** a camera, mic or shared screen that is on shows on both devices, and one tap stops it.

Sending files, sharing the clipboard, notes and chat are not its job.

## Get it

Take the file for your device from [Releases](https://github.com/qa-p1/yfph/releases), once for the computer and once for the phone. The computer shows a code, and the phone scans it. Each release says how to install it.

- **Android 7 or later:** `yfph-android-arm64.apk`, or `yfph-android-universal.apk` if it does not fit your phone. Allow your browser to install apps.
- **iPhone and iPad, iOS 15 or later:** `yfph-ios-unsigned.ipa`. It is unsigned, so it needs a sideloading tool: add `altstore.json` as a source in AltStore or SideStore, or open the file with Sideloadly. With a free Apple ID it has to be renewed every 7 days.
- **Windows 11, or Windows 10 22H2:** `yfph-windows-setup.exe`, or `yfph-windows-x64.zip` without installing. SmartScreen warns: press More info, then Run anyway. It asks once more for the camera and the firewall.
- **macOS 13 or later:** `yfph-macos.dmg`. macOS refuses the first time: open System Settings, Privacy and Security, Open Anyway.
- **Linux (Debian 12, Ubuntu 22.04, Mint 21 or later):** `yfph-linux-amd64.deb`, `yfph-linux-x86_64.AppImage` or `yfph-linux-x64.tar.gz`. The camera, pointer and keys need your password once.

yfph is built and tested by machines, and some things have not been tried on real devices yet. They are listed in [docs/device-tests.md](docs/device-tests.md).

## How it works

- **Flutter** draws every screen on every device.
- **A core in Rust** holds the keys, pairing, the encrypted link and the messages.
- **`yfph-engine`**, a program on the computer, does the system work: the virtual camera and mic, the pointer and keys, and the rest.
- **Video and sound** use WebRTC directly between the devices, with no servers.

## Privacy

yfph has no account, no ads and no analytics, and nobody counts what you do. Phone and computer talk to each other directly and encrypted, over your own network or a cable.

- **The internet:** only for a download that you start. That is speech and translation models from Hugging Face, and on Windows the free drivers that some features need, from the pages of their makers.
- **Your own network:** also a TV, lamp or OBS when you add one, and what a plugin of yours names.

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

## Build it

You need Flutter 3.50.3 and Rust 1.97, and on every computer CMake and Clang. On Ubuntu, `.github/linux_packages.sh` installs the system packages.

```sh
flutter pub get
flutter build linux          # or: windows, macos
dart run tool/engine.dart build
```

`YFPH_FAKE=1 flutter run` shows every page with made-up devices. `YFPH_DIR=/some/folder` keeps a second yfph apart, and `YFPH_ENGINE=/path/to/yfph-engine` uses another engine.

Checks before a commit:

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

The rules are in [AGENTS.md](AGENTS.md).

## Where things are

- `lib/`: the Flutter app. `app/`, `core/`, `ui/`, `media/`, and the pages in `phone/` and `desk/`.
- `packages/yf_kit/`: the [design that all yf apps share](packages/yf_kit/README.md). It is not changed here.
- `packages/flutter_webrtc/`: the WebRTC of phones, with a few additions.
- `rust/core`: messages, pairing, encryption and the link. `rust/bridge` brings it into the phone app.
- `rust/engine`: `yfph-engine`, the program on the computer that does the work and is the command line. `rust/screen` gets pictures from Wayland.
- `native/`: the [camera for Windows](native/windows/vcam/README.md) and the microphone for macOS.
- `examples/plugins`: example plugins.
- `web/`: the pages for party guests and a class. `site/`: the page that the code opens.
- `docs/`: [what it does](docs/spec.md), [how it is built](docs/architecture.md), [design](docs/design.md), [plan](docs/plan.md), [plugins](docs/plugins.md), [what was found out](docs/findings.md) and [what needs a real device](docs/device-tests.md).

## The yf series

- [yfdm](https://github.com/qa-p1/yfdm): your fav download manager.
- [yfmp](https://github.com/qa-p1/yfmp): your fav music player.
- [yfme](https://github.com/qa-p1/yfme): your fav me, one private chat with yourself.
- [yfph](https://github.com/qa-p1/yfph): your phone as the hardware your computer is missing.
- [yfvp](https://github.com/qa-p1/yfvp): your fav video player.

## Licence

[MIT](LICENSE). The licences of what yfph is built on are in the app, under About.

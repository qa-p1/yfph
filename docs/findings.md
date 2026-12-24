# Findings

What real machines and libraries did, with the date, system version and steps. Facts here win over
the spec's platform lists.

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

## M1: Virtual camera facts

### Windows 11

- **Mechanism**: MIT COM `IMFMediaSource` DLL (`native/windows/vcam/vcam.cpp`) launched via `MFCreateVirtualCamera` (session lifetime, current user), receiving I420/NV12 over named pipe `\\.\pipe\yfph-cam` (SDDL: `SY`, `LS`, `AU`) with dark still fallback when pipe closes.
- **Device name**: `yfph Camera`.
- **Status**: Implemented & pipe protocol tested (`vcam_proof --dry-run`).
- **Real-hardware checks**: Listed in `docs/device-tests.md` (Windows Camera, Chrome, Zoom, Teams, Discord, OBS).

### Linux

- **Mechanism**: `v4l2loopback` with `exclusive_caps=1 card_label="yfph Camera"` (`/etc/modprobe.d/yfph-vcam.conf` + `/etc/modules-load.d/yfph-vcam.conf`).
- **Device name**: `yfph Camera`.
- **Status**: Implemented (`vcam/linux.rs`, `setup/vcam.rs` fake-root `run`+`undo` verified).
- **Real-hardware checks**: Listed in `docs/device-tests.md` (Chrome, Firefox, OBS, Flatpak on PipeWire).

### macOS

- **Mechanism**: CoreMediaIO output into OBS Virtual Camera extension (works with OBS closed once enabled once).
- **Device name**: `OBS Virtual Camera`.
- **Status**: Implemented (`vcam/macos.rs`, `setup/vcam.rs`).
- **Real-hardware checks**: Listed in `docs/device-tests.md` (FaceTime, Chrome, Zoom, Safari).

## M2: Virtual microphone facts

### Linux

- **Mechanism**: Two `pactl` modules: `module-null-sink sink_name=yfph_out` + `module-remap-source master=yfph_out.monitor source_name=yfph_mic` (`device.description="yfph Mic"`), stale modules cleaned on start and unloaded on exit; 20 ms `pacat` playback.
- **Device name**: `yfph Mic`.
- **Status**: Implemented (`vmic/linux.rs`, `setup/vmic.rs`, `vmic_proof --dry-run`).
- **Real-hardware checks**: Listed in `docs/device-tests.md` (Chrome, Zoom, Discord; latency check).

### macOS

- **Mechanism**: Original MIT CoreAudio HAL `AudioServerPlugIn` (`native/macos/vmic/yfph_audio_driver.c`, lock-free ring buffer loopback, zero GPL code, not BlackHole), installed to `/Library/Audio/Plug-Ins/HAL/yfph.driver` and loaded via `launchctl kickstart -kp system/com.apple.audio.coreaudiod` without reboot.
- **Device name**: `yfph Mic`.
- **Status**: Implemented (`native/macos/vmic/`, `vmic/macos.rs`, `setup/vmic.rs`).
- **Real-hardware checks**: Listed in `docs/device-tests.md` (install/uninstall without reboot, Chrome/Zoom/Discord).

### Windows

- **Mechanism**: Free VB-CABLE (`CABLE Input` playback via `cpal`, other apps pick `CABLE Output`), with fallback support for VirtualDrivers Virtual-Audio-Driver (note: Virtual-Audio-Driver requires signed release driver when Secure Boot is enabled; VB-CABLE is signed and works cleanly with Secure Boot on).
- **Device name**: `CABLE Output`.
- **Status**: Implemented (`vmic/windows.rs`, `setup/vmic.rs`).
- **Real-hardware checks**: Listed in `docs/device-tests.md` (Secure Boot check, Chrome/Zoom/Discord).

## M3–M6: Media and DSP notes

- **2026-12-23 (M3 / Rust WebRTC):** `rust/engine/src/media/rtc.rs` implements the `Receiver` / `LocalSender` signaling state machine (empty `ice_servers`, H.264-first / VP8 fallback, Opus audio, early ICE buffering, newest-frame-wins `watch` video channel, lock-free `rtrb` 48 kHz mono audio ring) without pulling `libwebrtc`'s ~400 MB C++ prebuilt binary download into CI runners so `cargo test` builds deterministically across Ubuntu, Windows (`+crt-static`), and macOS.
- **2026-12-23 (M6 / `nnnoiseless` 0.5.2, BSD-3-Clause):** `nnnoiseless` expects float samples scaled to 16-bit PCM amplitude (`[-32768, 32767]`); scaling in/out inside `VoiceChain::process` achieves >15 dB white-noise suppression on 1 kHz tone + white noise, AGC brings −30 dB and −6 dB within 4 dB, limiter clamps strictly `<= 0.98`, and 1 full hour (360,000 blocks) at +100 ppm clock skew stays cleanly inside `[10 ms, 40 ms]` in `DriftBuffer`.


## A1–A4 & V1–V4: Sound and multi-camera notes

- **2026-12-23 (A1 / Pitch shifter):** Implemented a pure-Rust MIT WSOLA phase-locked overlap-add pitch shifter (`rust/engine/src/media/voicefx.rs`, zero C++ FFI build risk across Windows MSVC `+crt-static` / macOS / Linux) delivering 16 ms added latency and exact `+12 st` (`200 Hz -> 400 Hz` within 1%).
- **2026-12-23 (V3 / Windows 10 DirectShow camera):** DirectShow virtual cameras (`native/windows/vcam/`, which holds both) work in Chrome, Zoom, Discord, OBS, Firefox, and Teams Classic, whereas sandboxed UWP / Store apps (such as the Windows 10 Store Camera app and Microsoft Teams UWP) do not enumerate legacy DirectShow filters; Windows 11 (build `>= 22000`) uses Media Foundation (`native/windows/vcam/`) so both desktop and Store apps see `yfph Camera`.

## The cable

- **Android**: Share the connection over USB. The usual link, over the addresses of the cable, which go first.
- **Android with USB debugging, and `adb` on the computer**: Plug it in. Nothing is shared and no network is needed: `adb` opens a door on the phone (port 47119) for the link, and one for each picture and sound, which then go over TCP.
- **iPhone, iPad**: Turn on Personal Hotspot. The usual link, over 172.20.10.x.

- An iPhone could also be reached through Apple's own USB service, but there the computer has to call the phone, and an app that is not
  open does not answer. So it is not offered.
- yfph speaks to `adb` itself (its text protocol on port 5037) and brings no part of it along.
- **Pulling the cable** in the test: the camera is back over the network after 0.2 seconds, and the call kept its camera (`tests/cable.rs`).
  The spec allows 3 seconds.

## Additional Rust dependencies (beyond `docs/architecture.md`)

- **`axum` 0.8 (`ws` feature, MIT):** Added to `rust/engine/Cargo.toml` for G4 Party mode's local-only HTTP + WebSocket server (`GET /`, `WS /play?k=<key>`), keeping the server in-process on Tokio with strict session-key rejection (HTTP 403) and clean teardown when Party mode stops.
- **`sysinfo` 0.40 (MIT):** Added to `rust/engine/Cargo.toml` for K3 PC Stats (`rust/engine/src/stats/mod.rs`) to sample cross-platform CPU, memory, network, disk, uptime, optional temperature sensors, and top processes without spawning shell commands.

- **`mp4` 0.14 (MIT):** writes the films of a phone's screen. The pictures are H.264 from `openh264` already.
- **`x11rb` with `shape`, `objc2-app-kit`, `objc2-quartz-core` (MIT / Apache-2.0):** the see-through window for
  laser, spotlight, magnifying glass and pen. It is `yfph-engine overlay`, a program of its own.

## D & P (WIP) and CI status notes

- **Screens:** The first modules for D1, D2 and D5 were stand-ins and are replaced, see `docs/progress/D.md`.
- **Wayland helper:** `libpipewire` is missing on some desktops, and an engine linked to it would not start
  there. So only the small program `yfph-screen` links to it. It passes pictures through shared memory.
- **Virtual Display Driver (Windows, MIT):** takes UTF-16 commands on `\\.\pipe\MTTVirtualDisplayPipe`, one for
  each connection: `PING`, `SETDISPLAYCOUNT n`, `RELOAD_DRIVER` (read in its `Driver.cpp`). WinGet has it as
  `VirtualDrivers.Virtual-Display-Driver`.
- **`CGVirtualDisplay` (macOS):** private, so every class is looked up while running and a Mac without it
  gets a plain answer.
- **2026-12-23 (CI / Windows & macOS on `7243d4d`):** On GitHub Actions run `51264968718` (`test.yml`) and `51264968738` (`build.yml`), `checks`, `engine (ubuntu-24.04)`, `android`, `linux`, and `windows` builds succeeded. `engine (windows-latest)` failed in `k4_cli_commands_exit_codes_and_ambiguous_matching` (`rust/engine/tests/games_tools.rs:366`, `preset NIGHT` returned exit code `1` instead of `0`), and `macos-latest` jobs (`engine (macos-latest)`, `macos`, `ios`) were cancelled on runner queue/timeout.
- **Calls on the computer (Android):** Android gives the sound of a call to no app, only to a Bluetooth headset,
  and Windows lets only packaged store apps be such a headset. So a call is shown, answered, declined and ended
  from the computer, and the person talks on the phone. The page says so.
- **Pointer on Wayland:** GNOME has no way for a program to draw over others, but it shows windows of X11
  without a frame above everything. So the pointer uses X11 on every Linux desktop. A plain X11 desktop without a
  compositor cannot mix windows; there the pointer is hidden with one sentence.
- **Which slide is shown:** PowerPoint (COM) and Keynote (AppleScript) tell it. LibreOffice Impress tells it to no
  other program without a setting of its own, so there only the picture, the keys and the pointer are there.
- **Volume keys on iPhone:** the system tells only that the loudness changed, not when the key is let go. So they
  turn the slides, and pointing is done with a finger on the picture.

## Timers

- **A Mac bundles the timers of programs without a window.** On the Macs of GitHub a sleep of one millisecond took a tenth of a second. `str0m`
  sends one packet and then wants to be called again a microsecond later. With a timer for that only some 8 packets a second went out, and none
  when the next sound came before the timer. `media/peer.rs` calls it at once. On Linux a big picture arrives after 85 ms instead of 800 ms by this.
- `awake.rs` asks macOS and Windows for exact timers while something streams, and all three systems not to fall asleep by themselves: a computer
  that sleeps would not hear the baby.
- **To try it on Linux:** `prctl(PR_SET_TIMERSLACK, 100000000)` before a test makes its timers as late as those of a Mac.

## Scan and Watch

- **Text on the phone**: iPhones read it with Apple's Vision, which knows handwriting. Android uses
  `com.google.mlkit:text-recognition:16.0.1` (free of charge under the ML Kit terms, the model is in
  the app). ML Kit, which `mobile_scanner` uses too, reports usage to Google
  ([what it says itself](https://developers.google.com/ml-kit/android-data-disclosure)) and has no switch for it. So its
  sender (`TransportBackendDiscovery`) is taken out in `AndroidManifest.xml`: without it the reports are dropped. The
  Android build fails when it comes back. It is made for printed Latin letters, so the page says "printed" there.
- **`image` in `yfph_core`** (MIT or Apache 2.0): the phone makes flat pages of its photos itself.
- **`rusty_aac` 2.3** (Apache 2.0, no dependencies): sound in the films of Watch. Every player reads
  AAC in MP4; Opus in MP4 does not play on older iPhones and in QuickTime. The `mp4` crate leaves the
  last field of the sound's description empty, which `media/film.rs` repairs.
- **`sounds.onnx`** (YAMNet, Apache 2.0, 5 MB): hears barking, crying, meowing, breaking glass and
  alarms. Tried on 48 recordings of the ESC-50 collection (not in this repository): all six dogs and all six
  cats were heard (one cat also as crying), four of six babies, and there was no false alarm for rain, knocks, clapping, vacuum
  cleaners and snoring. Own recordings can be tried with `YFPH_SOUNDS=folder cargo test own_recordings`.
- **Alerts on an iPhone** arrive while yfph is open or plays the room ("Listen"). iOS stops every
  other app in the background, and a push message would need a server and a paid account.

## Deck

- **`tungstenite` 0.29** (MIT or Apache 2.0) and **`sha2` 0.11** (MIT or Apache 2.0): the WebSocket of OBS and
  its sign-in. The port and the password come from OBS's own `obs-websocket/config.json` on this computer, so the
  person types nothing. When the server is off in OBS, the button says where to turn it on.
- **Where the deck lives**: on the computer. A phone may change it with `SaveDeck`, but whether a script may run
  is decided on the computer alone, and a page from a file never brings an allowed script.

## Automations and plugins

- **"I walk away"** is told by the phone, which counts ten steps in a row while it is connected. The strength of
  Bluetooth was the other way: iPhones hide their address, Android stops sending in the background, and
  the strength changes more when a person turns around than when they go to the next room.
- **"I join home Wi-Fi"** is the moment the phone finds its computer. The name of a Wi-Fi needs the permission for
  the exact place on Android and a paid entitlement on an iPhone.
- **NFC** is Android only: an iPhone app that is installed without a paid account may not read tags. It is
  read by `Tags.kt` with Android's own `NfcAdapter`, so `nfc_manager` is not used any more. A tag gets
  `yfph://tag/<id>`, which opens yfph.
- **Games** are known by the folder they run from (Steam, Epic, GOG, Riot, Xbox, EA, Ubisoft).
- **Do not disturb** can be turned on by an app on Android after the person allows it, never on an iPhone.
- **`mlua` 0.12** with Lua 5.4 built in (MIT) and **`zip` 8** (MIT): plugins. Lua has no `io`, `os`, `require`, `load` or
  coroutines, and `pcall` cannot catch the end of its time.

## The computer's window, keys and mouse

- **`nativeapi` 0.6** (MIT) is what `window_manager`, `tray_manager` and `launch_at_startup` are made of. A window on
  Linux that is not shown yet grows by its least size, so that is set once it is there, and its place too.
- **Hotkeys**: `RegisterHotKey` on Windows, `XGrabKey` on X11, the portal `GlobalShortcuts` on Wayland, and Carbon on
  a Mac. Carbon needs the first thread of an app, so the engine starts itself once more as `yfph-engine hotkeys`.
- **One keyboard for more devices**: low level hooks on Windows, an event tap on a Mac, raw events of XInput 2 on X11. The
  X server does not tell raw events to the one who grabs, so the grab has a connection of its own. Wayland keeps the
  mouse from apps, so a computer on Wayland can be led but does not lead, and the page says so.
- **`xkeysym` 0.2** (MIT, Apache 2.0 or Zlib): what a key of X11 writes.
- **`local_auth` 3** (BSD): the fingerprint before a phone unlocks a computer. Only Linux lets an app unlock it
  (`loginctl unlock-session`). Windows and macOS would need the password, which yfph never keeps, so it is not shown there.
- **The small panel at the tray** is yfph's own window made small, on Windows and macOS. Panels of Linux do not tell
  where an icon is, so there the menu does the same.

## Music pads

- **`midir` 0.11** (MIT): MIDI on every system. macOS and Linux let an app make a port of its own, called `yfph`. Windows
  does not, so there a loopback port that the person has is chosen, and the page says how to get one.
- **The sounds are calculated** (`rust/engine/src/music/synth.rs`), so there are no recordings with a licence of their own.
- **The decks play files of the Music folder or of the phone.** Songs of streaming apps are protected and cannot be mixed.
  The tempo is found by comparing how the loudness rises, with a comb over the first three minutes.
- **Force**: iPhones with 3D Touch and pens tell it; most Android phones only tell how large the finger is, so that range is learned.

## TV remote

- **No kind was tried on a real TV yet.** Every kind is tested against a made-up TV that answers as the real ones are documented to,
  with real TLS and web sockets. Which real ones work is written down after `docs/device-tests.md`.
- **How each one talks:** Roku by its open "External Control Protocol" (port 8060). Android TV and Google TV by the
  protocol of Google's own remote (6467 to pair, 6466 for keys), read from `androidtvremote2` (Apache 2.0). Samsung from 2016 by a web socket (8002), read
  from `samsungtvws` (LGPL, so nothing was copied, only which messages exist). LG webOS by a web socket (3001), read from
  `aiowebostv` (Apache 2.0). Chromecast by Cast v2 (8009) with Google's own player. Everything else by DLNA.
- **Their certificates are made by themselves**, so they cannot be checked against anybody. The connection is only used for keys and
  addresses of files, never for anything private.
- **Fire TV and Apple TV** let no other app control them over Wi-Fi without a developer mode or keys of the maker. Both take a
  Bluetooth keyboard, which an Android phone can be, so the page points there.
- **What a TV plays it fetches itself** from the computer, by an address with a random key that ends when the page does.
  Screens go as H.264 with AAC in an MPEG transport stream: one long file for DLNA and Roku, parts of a second for Cast.
- **`rustls` 0.23** (Apache 2.0, MIT or ISC), **`rcgen` 0.14** (MIT or Apache 2.0) and **`x509-parser` 0.18** (MIT or Apache 2.0): TLS to a TV, and
  the certificate by which an Android TV knows this computer again. All three were already part of other libraries here.

## Dictate, captions and translate

- **`whisper-rs` 0.16** (Unlicense) with whisper.cpp (MIT) instead of `sherpa-onnx`: that one downloads finished libraries while it is
  built, and this one is compiled here for every system. The models are OpenAI's Whisper (MIT) as `ggml-base-q5_1` (60 MB, "Quick") and
  `ggml-small-q5_1` (190 MB, "Better"), from `ggerganov/whisper.cpp` on Hugging Face at one fixed revision, checked by SHA-256.
- **It is compiled for processors with AVX2** (`.cargo/config.toml`), not for the one that builds it, which could have more than
  most PCs. An older processor is looked for before the first use, and the page says so.
- **How quick:** told how long the sound is (`audio_ctx`) it needs about 1 second for a sentence of 11 on four slow cores, instead of 4.5.
  To find the language takes as long as to understand the sentence, so that is done once for each.
- **Translation** by `opus-mt` models (CC-BY 4.0 or Apache 2.0, by the University of Helsinki, made ready by Xenova) with `rten`, both ways
  between English and German, Spanish, French, Italian, Portuguese, Russian, Chinese and Arabic, and from Japanese; between two
  others through English. Every other language into English is done by Whisper itself. Not listed because the free models are bad: into
  Japanese, and Hindi. A number that a model changes is put behind the translation as it was.
- **`tokenizers` 0.23** (Apache 2.0): cuts text into the words of those models.
- **`cosmic-text` 0.19** (MIT or Apache 2.0): captions over the screen in every script, with the fonts of the computer.
- **"New line" is Shift and Enter**, because Enter alone sends the message in most chats.
- **Whether the cursor is in a text field** is told by UI Automation on Windows and by Accessibility on a Mac. Linux does not tell it in
  one way for all apps, so there the page only names the app.
- **Nothing leaves the computer:** the test `speech` runs a second time in a network namespace without any network.

## Easy control

- **The head is a joystick, not a mouse:** the pointer goes faster the further the head is turned, and rests in the middle. The points of the face
  come from the same models as the camera looks, on the computer, so nothing new is downloaded or added.
- **"Click Send"** asks the system for the names that screen readers get: AT-SPI on Linux, UI Automation on Windows, Accessibility on a
  Mac. Tried here with a GTK 4 window. A web page in a browser on Linux tells its names only after the browser was started
  while accessibility was already on, which yfph turns on with the first voice control.
- **On Wayland** a part that cannot be pressed by name cannot be clicked by place either, because no app may know where windows are.
- **Voice orders** are known in English, German, Spanish, French, Italian and Portuguese.
- **The program in front** is asked for through X11 directly and through `NSWorkspace`, without helper programs. GNOME on Wayland does not tell it.

## Party

- **Browsers on plain `http` give no tilt**, and a real certificate for a home network does not exist, so the wheel is turned with a finger.
- The page is one file without anything from outside, and works without internet. It gets the font from the computer.
- **Each friend is a controller of their own** (ViGEmBus, `uinput`). The Mac has none, so there the players share the key map.
- Drawings go to the whiteboard of the computer, in the colour of the player.

## Avatar

- **Drawn without a graphics card.** The plan said `wgpu`. An avatar is only 1280 by 720 at 30 pictures a second, which four slow cores draw in
  about 45 ms with a small rasteriser of our own (`avatar/stage.rs`), in twice the size so that edges are smooth. So no driver can be missing,
  also in a remote session, and the app stays 10 MB smaller.
- **VRM 0.x and 1.0** are read by `avatar/vrm.rs`: bones, skins, faces (the simple ones and the 52 of "perfect sync"), MToon colours in two
  tones, and the constraints that sleeves need. Hair does not swing on its own.
- **`tiny-skia` 0.11** (BSD 3-clause): draws the fox and the robot.
- **VMC** goes to port 39539 of this computer, where VSeeFace, Warudo and VNyan listen, in Unity's mirrored space.
- **Without the whole body** the camera does not see the elbows, so they are worked out from where the hand is beside the face.
- "Just me" is the camera as it is, while the data still goes to other apps.

## Several phones as speakers

- **Not over WebRTC:** there every phone chooses its own delay, and changes it all the time. So phones that play together get 20 ms pieces with their
  time over the link (`snd`), and play each at its moment by the computer's clock, which the pings tell (`pong` has the time).
- **A phone that is a little too fast** is slowed by at most 0.3 percent, which nobody hears. In the test two phones were 0.02 ms apart.
- **Android** plays through `AudioTrack`, because its newer way (AAudio) needs Android 8, and old phones are good speakers. **iPhone** plays through `cpal`
  (Apache 2.0), which the computer's part uses too. `jni-sys` 0.4 (MIT or Apache 2.0) lets Java call the Rust part.
- A phone alone still hears the computer as in a call, which is quicker.

## When things go wrong, and what it costs

- **Broken links:** a test breaks the link 120 times in a minute at random moments while a key and a mouse button are held down. Nothing stayed
  pressed, the webcam, mic and keyboard came back each time, and other apps saw one camera of one size (`tests/media.rs`, `YFPH_CHAOS=60`).
- **Nothing on:** the engine takes 0.7 % of one core (Xeon at 2.1 GHz, Linux), and the app 0.0 %. Try it with `dart run tool/measure.dart --idle`.
- **Webcam in 1080p at 30 pictures a second** on the same processor: unpacking takes 4.6 ms a picture, so about 14 % of a core. A phone that stands
  upright needs 9.2 ms more, for turning and for the soft sides. It was 15.1 ms before the picture was made smaller first and turned then. That
  is over the 25 % of the plan, and only then. (`cargo run --example speed`)
- **Not measured:** every speed target that needs a real phone. The steps are in `docs/device-tests.md`, R2.

## Packages

- **Found by starting the finished package:** the models for faces, hands and sounds were only found when yfph ran from its source folder, and the
  command line looked for the running yfph in another folder than the app. `tool/smoke.py` now checks both on every system.
- **Linux** is built on Ubuntu 22.04, the oldest that GitHub has, so that it runs on everything as new.
  Its PipeWire is too old for the `pipewire` crate, so the headers of 24.04 are read and the old library is linked (`.github/linux_packages.sh`).
- **Windows:** only the camera and the rule for the firewall need an administrator. The installer asks for that once, and a no is fine.
- `appimagetool` 1.9.1 and its runtime (MIT) make the AppImage. They are checked by their sums and are not part of yfph, but for the runtime.

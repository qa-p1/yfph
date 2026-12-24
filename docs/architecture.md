# yfph: how it is built

How yfph is built: its parts, the link, the messages and each system.

## The shape

```
 PHONE (Android, iOS)                              COMPUTER (Windows, macOS, Linux)
┌───────────────────────────┐                    ┌───────────────────────────────────┐
│ Flutter app               │                    │ Flutter app (window and tray)     │
│  screens → CoreApi        │                    │  screens → CoreApi                │
│  flutter_webrtc: camera,  │                    └──────────┬────────────────────────┘
│  mic, playing video       │                      loopback │ JSON + preview pictures
│ Rust `bridge` + `core`:   │   encrypted link   ┌──────────┴────────────────────────┐
│  keys, pairing, link      │◄──────────────────►│ `yfph-engine` (Rust program)      │
└───────────────────────────┘   TCP + Noise      │  core, input, deck, media         │
             video and sound: WebRTC, direct     │  → virtual camera, virtual mic    │
             ◄──────────────────────────────────►│  → mouse, keyboard, apps          │
                                                 └───────────────────────────────────┘
```

- **Flutter** draws every screen on every device.
- **`core`** (Rust library) holds keys, pairing, the encrypted link and the messages. Phones use it
  through `bridge`; the engine uses it directly.
- **`yfph-engine`** (Rust program) does all system work on the computer. It is its own process, so
  heavy video never makes the window stutter, its WebRTC library never clashes with the one inside
  `flutter_webrtc`, and the command line is the same program.
- **Video and sound** use WebRTC directly between the devices with no servers: `ice_servers` is
  empty. Its setup messages travel over the encrypted link, which is what makes it trusted.

## Fixed choices

- **Flutter / Dart**: 3.50.3 / 3.14.
- **Rust**: stable, 1.97 or later, edition 2021.
- **App id**: `io.github.qap1.yfph`.
- **Lowest systems**: Android 7 (24), iOS 15, Windows 10 22H2, macOS 13, Ubuntu 22.04 or like it.
- **Licence**: MIT.

**Dart packages** (these resolve together): `flutter_riverpod ^3.5.0`, `go_router ^18.2.1`,
`flutter_webrtc ^1.8.0`, `flutter_rust_bridge 2.13.0`, `bonsoir ^7.1.5`, `mobile_scanner ^7.5.1`,
`qr_flutter ^4.1.0`, `tray_manager ^0.9.2`, `window_manager ^0.7.2`, `launch_at_startup ^0.6.0`,
`permission_handler ^13.1.1`, `flutter_foreground_task ^11.0.3`, `flutter_secure_storage ^11.2.0`,
`wakelock_plus ^1.8.0`, `screen_brightness ^2.1.12`, `battery_plus ^7.1.2`, `sensors_plus ^7.1.1`,
`package_info_plus ^10.2.2`, `device_info_plus ^13.3.0`, `path_provider ^2.1.7`,
`file_picker ^13.6.3`, `share_plus ^13.3.1`, `app_settings ^9.1.0`,
`uuid ^4.7.0`, `material_ui ^1.1.0`, `yf_kit` from `packages/yf_kit`.

**Rust, core:** `snow 0.10`, `spake2 0.4`, `blake3 1`, `tokio 1`, `serde 1`, `serde_json 1`,
`base64 0.23`, `rand 0.8`, `if-addrs 0.16`, `thiserror 2`, `log 0.4`. **Bridge:** core and
`flutter_rust_bridge =2.13.0`. **Engine:** core and `mdns-sd 0.23`, `clap 4`, `libwebrtc 0.5`,
`nnnoiseless 0.5` (no default features), `biquad 0.6`, `rtrb 0.4`, `cpal 0.18`, `obws 0.15`,
`active-win-pos-rs 0.11`, `global-hotkey 0.11`, `ort` (2.0, still a release candidate, so pin it), `image 0.25`, `rodio`; Linux: `evdev
0.13`, `v4l 0.14`, `libpulse-simple-binding`; Windows: `windows`; macOS: `cidre` or `core-graphics`.

**Rust, engine, for the groups after M:** `signalsmith-stretch 0.1` (A1), `windows-capture 2` and
`screencapturekit 12` (A3, D2), `ashpd 0.14` and `pipewire 0.10` (D1, D2), `axum 0.8` with WebSockets (G4,
D6), `adb_client 4` and `idevice 0.1` (K1), `sysinfo 0.40` (K3), `wgpu` (V4), `whisper-rs 0.16` and `cosmic-text 0.19` (T1), `midir
0.11` (T2), `mlua 0.12` with Lua built in (U2). All are MIT, Apache 2.0 or alike. Turn off features of a
library that bring in anything else.

`libwebrtc` downloads a ready-made library from GitHub when it is first built. On Windows it needs
`target-feature=+crt-static`. Put that in `.cargo/config.toml` at the repository root.

## Folders

```
lib/
  main.dart
  app/         app.dart, router.dart, boot.dart (picks RealCore, EngineCore or FakeCore)
  core/        core_api.dart, models.dart, commands.dart, real_core.dart (phone),
               engine_core.dart (computer), fake_core.dart, failure.dart, log.dart, store.dart
  media/       camera_sender.dart, mic_sender.dart, rtc_session.dart, preview.dart
  ui/          parts shared by screens, listed in design.md
  phone/       one folder per screen: home/, pair/, camera/, mic/, touchpad/, keyboard/, deck/, …
  desk/        one folder per page: shell/, home/, cameras/, sound/, deck/, input/, pair/, tray/
packages/yf_kit/        the look. Never edited here
rust/
  Cargo.toml            workspace: core, bridge, engine
  core/src/             identity.rs trust.rs offer.rs wire.rs handshake.rs link.rs message.rs hub.rs
  bridge/src/           api.rs (the three functions phones call)
  engine/src/           main.rs cli.rs ipc.rs session.rs
                        input/ (mod keymap windows macos linux)
                        media/ (rtc fx voice framing) vcam/ (mod windows macos linux)
                        vmic/ (mod windows macos linux) deck/ apps/ setup/ discovery.rs
                        gamepad/ overlay/ party/ usb.rs stats/ wall/ watch/ edge/ track/
                        avatar/ speech/ midi/ access/ auto/ plugins/ tv/
web/                    party/ and view/: small pages the engine serves to browsers on the network
rust_builder/           cargokit glue that builds `bridge`, for Android and iOS only
native/
  windows/vcam/         C++ virtual camera library
  macos/vmic/           audio plug-in
site/                   one page on GitHub Pages: download links, opened by the QR
test/                   mirrors lib/; test/support/shots.dart makes screen pictures
tool/                   engine.dart (build the engine and copy it next to the app), check_imports.dart
```

**Who may import whom:** `phone` and `desk` use `ui`, `core`, `media`. `ui` uses `core`
only (it reads the state and sends commands, and knows no screen). `core` uses no screen. `phone` and `desk` never use each other. `tool/check_imports.dart`
checks this in CI.

---

## CoreApi: what screens talk to

Screens know only this. `FakeCore` (made-up devices and levels), `RealCore` (phone) and `EngineCore`
(computer) implement it.

```dart
abstract interface class CoreApi {
  CoreState get now;
  Stream<CoreState> get states;             // a new value on every change, latest first on listen
  Stream<CoreEvent> get events;             // moments: Toast, RingRequest, KeyframeNeeded, RtcSignal
  Stream<List<double>> levels(RoleId role); // 0..1, about 20 a second, last 24 values
  Stream<PreviewFrame> preview(String deviceId); // computer only, at most 15 a second
  Future<void> run(Command c);              // throws AppFailure
  void input(InputEvent e);                 // never waits, never throws
  Future<void> dispose();
}

final coreProvider = Provider<CoreApi>((ref) => throw UnimplementedError());
final stateProvider = StreamProvider<CoreState>((ref) => ref.watch(coreProvider).states);
```

```dart
enum DeviceKind { windows, macos, linux, android, ios }
enum LinkStatus { off, searching, connecting, connected, reconnecting }
enum RoleId { camera, mic, touchpad, keyboard, media, deck, slides,
  gamepad, pcSound, phoneSound, party,
  screen, remote, stream, draw, wall,
  watch, scan, shoot, avatar, dictate, pads, access }
enum RoleRun { off, starting, on, paused, failed }

class Device { String id; String name; DeviceKind kind; LinkStatus link; bool active;
  int? battery; bool charging; bool hot; int? pingMs; String? via; /* "Wi-Fi" or "USB" */
  Set<RoleId> can; DateTime? lastSeen; }
class FoundDevice { String id; String name; DeviceKind kind; List<String> addresses; int port; }
class RoleStatus { RoleRun run; Map<String, Object?> settings; String? usedBy; AppFailure? problem; }
class PairOffer { String link; String code; DateTime expires; }
class SetupItem { String id; SetupState state; String title; String why; }  // ok, needed, broken
class CoreState { Device me; List<Device> devices; List<FoundDevice> found; PairOffer? offer;
  Map<String, Map<RoleId, RoleStatus>> roles;   // by phone id
  Deck deck; List<Preset> presets; String? runningPreset; ComputerInfo? computer;
  List<SetupItem> setup; AppFailure? problem; }
class ComputerInfo { String? frontApp; String? frontAppName; double volume; bool muted; }
```

All of these are immutable, with `copyWith`, `==`, `toJson` and `fromJson`. JSON names are the Dart
names in snake_case.

**Commands** (`sealed class Command`, one class each, JSON tag in brackets): `ShowPairing`
(`pair.show`), `HidePairing` (`pair.hide`), `PairWithLink(link)` (`pair.link`),
`PairWithCode(device, code)` (`pair.code`), `UseDevice(id)` (`device.use`), `RenameDevice(id, name)`
(`device.rename`), `ForgetDevice(id)` (`device.forget`), `RingDevice(id)` (`device.ring`),
`StartRole(phoneId, role, settings)` (`role.start`), `ChangeRole(phoneId, role, settings)`
(`role.change`), `StopRole(phoneId, role)` (`role.stop`), `StopAll` (`role.stop_all`),
`SaveDeck(deck)` (`deck.put`), `RunButton(id, long)` (`deck.run`), `SavePresets(list)`
(`presets.put`), `StartPreset(id)` (`preset.start`), `StopPreset` (`preset.stop`),
`RunSetup(id)` (`setup.run`), `UndoSetup(id)` (`setup.undo`), `TestSetup(id)` (`setup.test`),
`SetVolume(v)` (`volume.set`), `SaveSettings(map)` (`settings.put`), `Quit` (`quit`).

**Failure codes** (`AppFailure(code, message, {fix})`): `wrong_code`, `old_code`, `not_ours`,
`not_found`, `refused`, `link_lost`, `no_permission`, `in_use`, `not_supported`, `needs_setup`,
`too_hot`, `engine_down`, `unknown`. Messages live in `lib/core/failure.dart`.

---

## Pairing

A working, tested version of the cryptography is in `reference/pairing/src/lib.rs`.

**The offer.** The computer makes one when its pairing page opens, and a new one every 5 minutes or
after it is used: a session id (16 random bytes), a 32-byte secret, a six-digit code, an expiry.
Nothing secret is written to disk or logs.

**The QR** holds `https://qa-p1.github.io/yfph/#p=<data>`. `<data>` is base64url without padding of
JSON: `{"v":1,"s":session,"k":secret,"pk":computer public key,"id":…,"n":name,"a":[addresses],
"p":port,"x":expiry in seconds}`. The part after `#` is never sent to a website, so an ordinary
camera app only opens the download page. The in-app scanner reads the data itself.

**Connecting.** The phone opens TCP to each address at once and keeps the first that answers. The first
frame is not encrypted: `{"v":1,"mode":"qr"|"code"|"link","s":session}`.

- `qr`: `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s` with the QR secret. The phone also checks that the computer's key is `pk`. Prologue: `yfph/1/pair/<session>`.
- `code`: The phone sends its SPAKE2 message, the computer answers with its own. The result, hashed with BLAKE3, is the secret for the same handshake. Session id and name come from discovery. Prologue: `yfph/1/pair/<session>`.
- `link`: `Noise_XX_25519_ChaChaPoly_BLAKE2s`. Each side checks that the other's key is one it trusts, and closes the connection if not. Prologue: `yfph/1/link`.

After a pairing handshake both send `hello`, both save the other as trusted, and the offer is used up.
A wrong code fails the handshake; the third failure replaces the offer. At most one pairing attempt
runs at a time. With "Ask before a new computer connects" on, the phone asks before saving.

**Trust store:** `trust.json` in the app's data folder: id, name, kind, public key, last addresses,
last seen. **Own key:** computers keep it in `identity.key`, readable by the owner only (mode 0600 on
macOS and Linux). Phones keep it in `flutter_secure_storage` and pass it to Rust at start.

## The link

- The computer listens on TCP 47110, or any free port if that is taken. `TCP_NODELAY` is on.
- Frame: 4 bytes of length, big-endian, then at most 65,535 bytes of Noise ciphertext. The first
  plaintext byte is 1 when the message goes on in the next frame, else 0. A message is at most 4 MiB;
  anything longer closes the link.
- `ping` every 2 seconds each way. No answer for 6 seconds: the link is lost.
- Reconnect: at once, then after 0.5, 1, 2, 4 and then every 5 seconds, and right away when the network
  changes or the device is discovered.
- Discovery: the computer announces `_yfph._tcp` with `id`, `name`, `kind`, `v=1`, and `s=<session>`
  only while its pairing page is open. Phones browse with `bonsoir`, because iOS allows only the
  system's own browsing without a paid account. Addresses from the last connection are tried too, so
  networks that block discovery still work.

## Messages

JSON objects with a tag `t`. Unknown tags and unknown fields are ignored, so an old app works with a
newer one. `hello.v` is the protocol version; a different major version shows "Update yfph on
<device>".

### Session

- `hello`: `v, id, name, kind, app, can[]`. Way: both.
- `ping`, `pong`: `n`. Way: both.
- `bye`: `why`: `closing`, `forgotten`, `switched`. Way: both.

### Roles

- `role.start`, `role.change`: `role, settings`. Way: computer to phone asks; phone starts it.
- `role.stop`: `role`. Way: both.
- `role.state`: `role, run, settings, used_by, problem`. Way: both.

### Video and sound

- `rtc.offer`: `s, sdp`. Way: both.
- `rtc.answer`: `s, sdp, of`. Way: both.
- `rtc.ice`: `s, c, mid, line`. Way: both.
- `rtc.close`: `s, of`. Way: both.

### Input

- `in.move`: `dx, dy`. Way: phone to computer.
- `in.point`: `x, y` (0 to 1 on the picture), `on` (stream). Way: phone to computer.
- `in.pen`: `x, y, on`, `p` pressure 0 to 1, `tx, ty` tilt in degrees, `e` eraser, `d` down, `n` near. Way: phone to computer.
- `in.scroll`: `dx, dy`. Way: phone to computer.
- `in.zoom`: `d`. Way: phone to computer.
- `in.button`: `b` (`left`, `right`, `middle`), `down`. Way: phone to computer.
- `in.key`: `code` (USB HID usage), `down`. Way: phone to computer.
- `in.combo`: `codes[]`. Way: phone to computer.
- `in.text`: `s`, `back` (characters to delete first). Way: phone to computer.
- `in.media`: `k` (`play`, `next`, `prev`, `mute`, `up`, `down`). Way: phone to computer.

### Deck, presets and state

- `deck.state`, `deck.put`, `deck.run`: deck; deck; `id, long`. Way: computer owns the deck.
- `presets.state`, `presets.put`, `preset.start`, `preset.stop`: list; list; `id`; none. Way: phone owns presets.
- `computer`: `ComputerInfo`. Way: computer to phone, on change.
- `phone`: `battery, charging, hot, cable`. Way: phone to computer, on change.
- `levels`: `role, v`. Way: computer to phone, 20 a second, only while watched.
- `ring`, `toast`: none; `code`. Way: both.

Movement is in logical pixels as floats. The phone gathers movement and sends once per display frame.
A computer accepts `in.*` only while the matching role is on for that phone. When a link closes, the
computer releases every key and button that phone was holding.

**Settings by role** (defaults first):
`camera {lens:"front", zoom:1.0, res:1080, fps:30, torch:false, mirror:true, rotate:0,
brightness:0, warmth:0, background:"none", blur:0.5, filter:"none", follow:false}`;
`mic {mode:"always", muted:false, denoise:true, echo:true, steady:true, monitor:false, bass:0,
voice:0, bright:0}`; `touchpad {speed:1.0, natural:true, tap:true}`;
`slides {buzz_min:5, length_min:20}`. Sliders run from -1 to 1 or 0 to 1.

## Media

One `RTCPeerConnection` per stream, named by `s`: `cam`, `mic`, `pcsound`, `screen`, `phone`, `pad`. **The
side that sends the media makes the offer.** This keeps streams independent and avoids both sides
offering at once. H.264 first for video, VP8 as the fallback; Opus for sound. Bitrate limits: 720p 4
Mbit/s, 1080p 10, 4K 30, times 1.5 at 60 fps.

**Camera path:** phone camera → `flutter_webrtc` → engine `NativeVideoStream` gives I420 pictures →
`fx` (background, filter, brightness, framing) → `VCam::push`. Effects run on the computer, so there
is one version of each effect and the phone stays cool. With no effect on, the picture passes through
untouched. Only the newest picture is kept: a slow step drops pictures, never queues them.

**Mic path:** phone mic → Opus → engine `NativeAudioStream`, 48 kHz mono, 10 ms blocks of 480 samples →
`VoiceChain` → `VMic::push`. Order: noise (`nnnoiseless`, whose block is also 480 samples) → gate →
steady volume → tone → voice effects → soundboard mix → limiter → meter. Echo removal runs on
the phone, which has the speaker.

**Preview in the window:** the engine sends RGBA pictures, at most 640 wide and 15 a second, only while
a page asks for them.

## Engine and its window

The Flutter app starts the engine if none is running. The engine listens on `127.0.0.1` at a free port
and writes `engine.json` (`port`, `token`, `pid`) in the data folder, readable by the owner only. Every
client sends the token first; without it the connection is closed.

Frame: 4 bytes of length, 1 byte of kind, then the body. Kind 0 is JSON: `{"id":1,"cmd":{…}}`,
answered by `{"id":1,"ok":true}` or `{"id":1,"error":{…}}`, and pushed `{"state":{…}}`,
`{"event":{…}}`, `{"levels":…}`. Kind 1 is a preview: device id (length byte, text), width and height
as `u16`, RGBA.

If the engine stops, the app shows "yfph is restarting" and starts it again, at most 3 times a minute.
If the app stops without `quit`, the engine waits 5 seconds and stops too.

## Phones: `bridge`

```rust
pub fn start(config: String, sink: StreamSink<String>) -> Result<(), String>; // JSON: dir, key, name, kind, can
pub fn send(message: String) -> Result<(), String>;                           // a Command as JSON
pub fn stop();
```

`sink` carries the same JSON as the engine's pushes. So `RealCore` and `EngineCore` share one decoder.

## Rust interfaces the tracks meet at

```rust
// core
pub struct Hub;                                  // every link of this device
pub enum HubEvent { Linked(DeviceId), Lost(DeviceId), Message(DeviceId, Message), OfferUsed(DeviceId) }
impl Hub {
    pub async fn new(cfg: HubConfig) -> Result<(Hub, mpsc::Receiver<HubEvent>), CoreError>;
    pub async fn listen(&self) -> Result<u16, CoreError>;
    pub fn make_offer(&self) -> Offer;
    pub fn drop_offer(&self);
    pub async fn pair_link(&self, link: &str) -> Result<DeviceId, CoreError>;
    pub async fn pair_code(&self, at: &Found, code: &str) -> Result<DeviceId, CoreError>;
    pub async fn connect(&self, id: &DeviceId) -> Result<(), CoreError>;
    pub fn send(&self, to: &DeviceId, m: Message);
    pub fn forget(&self, id: &DeviceId);
}

// engine
pub trait InputSink: Send {
    fn move_by(&mut self, dx: f32, dy: f32);
    fn scroll(&mut self, dx: f32, dy: f32);
    fn button(&mut self, b: MouseButton, down: bool);
    fn key(&mut self, hid: u16, down: bool);
    fn text(&mut self, s: &str, back: u32);
    fn release_all(&mut self);
}
pub trait VCam: Send { fn push(&mut self, p: &I420View<'_>) -> Result<(), VCamError>; fn used_by(&self) -> Option<String>; }
pub trait VMic: Send { fn push(&mut self, mono_48k: &[f32]) -> Result<(), VMicError>; }
pub trait Setup: Send + Sync { fn id(&self) -> &'static str; fn state(&self) -> SetupState;
    fn run(&self) -> Result<(), CoreError>; fn undo(&self) -> Result<(), CoreError>; fn test(&self) -> Result<(), CoreError>; }
```

---

## Each system

### Windows
- **Input:** `SendInput`. Text with `KEYEVENTF_UNICODE`.
- **Virtual camera, Windows 11:** `MFCreateVirtualCamera` with session lifetime and current-user access,
  and our COM library from `native/windows/vcam`. The installer registers it once under
  `HKEY_LOCAL_MACHINE`, which needs administrator rights. Windows loads it in its own service, so the
  engine hands over pictures through the named pipe `\\.\pipe\yfph-cam`, whose permissions allow the
  person and `LOCAL SERVICE`. When the pipe is closed the library shows a still picture. Start from
  Microsoft's virtual camera sample or [VCamSample](https://github.com/smourier/VCamSample); check the
  licence file before copying.
- **Virtual mic:** find an output device whose name starts with "CABLE Input" and play into it. Other apps
  pick "CABLE Output". The setup helper links to VB-Audio's page and shows which name to pick.
- **Firewall:** the installer adds a rule for `yfph-engine.exe` on private networks.
- **Package:** Inno Setup installer and a zip. The zip cannot do the webcam until "Set up webcam" is
  pressed, which asks for administrator rights.

### macOS
- **Input:** `CGEvent`. Ask with `AXIsProcessTrustedWithOptions`, then watch until it is allowed.
- **Virtual camera:** OBS Studio 30 or later installs a camera extension with an input stream. The engine
  finds the CoreMediaIO device "OBS Virtual Camera" and sends pictures into that stream. OBS must be
  installed and its virtual camera started once; it need not be open afterwards. Other apps show the
  name "OBS Virtual Camera", so our pages use that name on Mac.
- **Virtual mic:** an AudioServerPlugIn in `/Library/Audio/Plug-Ins/HAL/yfph.driver`, based on Apple's
  NullAudio sample: one output that the engine plays into, looped to one input called "yfph Mic". Do
  not copy from BlackHole, which is GPL.
- The app is not sandboxed and is signed ad hoc. The setup helper explains the first-open warning.

### Linux
- **Input:** `/dev/uinput` through `evdev`. One-time setup writes `/etc/udev/rules.d/60-yfph.rules`:
  `KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"`, through `pkexec`.
  Letters go through the current keyboard layout (`xkbcommon`). A character the layout does not have is
  pasted, and the old clipboard is put back.
- **Virtual camera:** `v4l2loopback` with `exclusive_caps=1 card_label="yfph Camera"`. Chromium lists the
  camera only with that option. Setup installs the distribution's package, writes the module options,
  and loads it.
- **Virtual mic:** `pactl load-module module-null-sink sink_name=yfph_out`, then `module-remap-source
  master=yfph_out.monitor source_name=yfph_mic` with the description "yfph Mic". Works with PulseAudio
  and PipeWire. Remove both on exit, and old ones on start.
- **App in front:** X11 through `active-win-pos-rs`; Hyprland and Sway through their sockets; KDE through
  a KWin script; GNOME on Wayland does not tell, so features that need it are hidden there.
- **Package:** `.tar.gz`, AppImage and `.deb`.

### Android
- Foreground service of type `camera` or `microphone` while that role is on, started while the app is
  open, with a Stop button in the notification.
- Keep a multicast lock only while browsing. Ask to ignore battery limits only if a role was cut off.
- The volume keys belong to Slides only while that page is open.

### iOS
- `NSLocalNetworkUsageDescription`, `NSBonjourServices` = `_yfph._tcp`, camera and microphone texts,
  background mode `audio` for the mic.
- No multicast, push or network-extension entitlements: they need a paid account.
- When the app leaves the screen with the camera on, the role becomes `paused` and the computer shows
  "Open yfph on your iPhone to continue".

## Files the app writes

In the app's support folder: `trust.json`, `settings.json`, `deck.json` (computer), `presets.json`
(phone), `pictures/` (own backgrounds and icons), `log.txt` (1 MB, then replaced). Write to a
temporary file, then rename. A file that cannot be read is renamed to `<name>.broken`, a fresh one is
made, and the app says so once.

## Tests

- **Rust unit and link tests** (next to the code, `rust/*/tests`): Two `Hub`s in one process over real loopback TCP.
- **Engine with recorders** (`rust/engine/tests`): `RecordingInput`, `RecordingCam`, `RecordingMic` stand in for the system.
- **Dart unit** (`test/core`): Models, stores, gestures.
- **Screens** (`test/phone`, `test/desk`): `FakeCore`, pictures from `test/support/shots.dart`.
- **Real system** (`yfph-engine check`): Prints one line per ability: ok, needs setup, or the reason.

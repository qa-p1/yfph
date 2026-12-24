# yfph: the plan

**Goal:** everything in `docs/spec.md`, on all five systems, in **one release**.

**Read first:** `AGENTS.md`, `docs/spec.md`, `docs/architecture.md`, `docs/design.md`.

**The result:** a draft GitHub release `v1.0.0` with a build for every system and every feature in it. There
is no smaller first version and no list of things for next time.

**A task has** Files (make these), Needs (what comes first), Gives (names others use, so keep them exact),
Tests (write first), and Done when (seen to work). Tick a box when everything under "What done means" in
`AGENTS.md` is true. What needs a real phone, TV or computer in the hand is not part of that: it is written in
`docs/device-tests.md`, and only the boxes that are nothing but such checks are still open.

**True for every task**
- Names, messages, folders and versions are the ones in `docs/architecture.md`. A new role, command or
  message is added there in the same commit as its code, with a fixture.
- Free only. No servers. Nothing goes to the internet.
- Android 24+, iOS 15+, Windows 10 22H2+, macOS 13+, Ubuntu 22.04 or like it.
- Every screen in any group follows the rules at the top of group S.

**Order.** F first, then the groups as written. After F, these can be done side by side: L with C, M, and S.
After M and C: A, V, G, K, D, P, W, T and U, in any order, but in number order inside a group. T1 comes
before X1, D2 before P1. R is last.

## Easy to miss

Each needs a test in the task named.

1. The phone locks, loses Wi-Fi or is killed while a key is held: the computer lets go of it (C1). The same
   for a gamepad's buttons and sticks (G1) and the pen (D5).
2. Two network cards, a VPN or a virtual adapter: pairing still finds the address that works (L3).
3. The computer sleeps and wakes with the webcam on: the picture comes back by itself (R1).
4. Text with emoji, accents or another script, from a phone keyboard that rewrites words: the computer ends
   with the same text (C2).
5. A phone turned sideways, a 4:3 tablet, or a cut between two cameras: right way up, not stretched, and the
   virtual camera's size never changes while an app uses it (M4, V1).
6. PC sound on a phone whose mic is on goes round in a loop: prevent it (A3).
7. A stranger on the Wi-Fi cannot join Party mode or a class without the QR (G4, D6).
8. If yfph stops while a virtual monitor exists, no window is left where nobody can see it (D1).
9. Notification text can hold one-time codes: never store or log it (P2).
10. An automation that starts itself stops, and a plugin gets only what the person allowed (U1, U2).
11. Watch says so when it stops working: a dead battery at 3 am is an alert too (W1).
12. Speech and tracking models are big: show the size, ask, allow cancel, check the file (T1, V4).

---

## F: foundation

### [x] F1: Project, checks and builds

**Files:** the Flutter project; `rust/` workspace with `core`, `bridge`, `engine`; `rust_builder/`;
`.cargo/config.toml`; `.github/workflows/{test,build}.yml`; `tool/{engine,check_imports}.dart`;
`lib/main.dart`, `lib/core/log.dart`; `CHANGELOG.md`; `LICENSE`

**Gives:** an app that opens on all five systems and shows the engine's or bridge's version.

- [x] Run `flutter create --org io.github.qap1 --platforms android,ios,windows,macos,linux --project-name yfph .`
      and keep this pack's `README.md` and `docs/`. Set the lowest systems. Set the formatter's page
      width to 100 and exclude `rust_builder/cargokit/**`, `build/**` and `packages/**` from the analyser.
- [x] Add the Dart packages from the architecture with exactly those versions.
- [x] Make the Rust workspace. `core` has `pub const PROTOCOL: u32 = 1;`. `engine` builds the binary
      `yfph-engine`; `yfph-engine --version` prints `yfph-engine 1.0.0`.
- [x] `flutter_rust_bridge_codegen integrate`, moved so that the Rust crate is `rust/bridge`. Remove
      `windows`, `macos` and `linux` from `rust_builder/pubspec.yaml`, so only phones build it.
- [x] `tool/engine.dart build [--release]` runs cargo and copies the engine next to the built app:
      `<app folder>/yfph-engine(.exe)`, on macOS `yfph.app/Contents/MacOS/yfph-engine`.
- [x] `tool/check_imports.dart` enforces "Who may import whom" and no `print` outside `log.dart`.
      Exit code 1 with file and line on a break.
- [x] Icons for every system from `assets/icon/icon.svg`, as `design.md` says.
- [x] `test.yml` runs every command from "Before every commit" on Ubuntu, and `cargo test` for `engine`
      on Windows, macOS and Ubuntu. `build.yml` makes the APK (arm64, arm32, x86_64 and universal), the
      unsigned IPA (`flutter build ios --release --no-codesign`, then zip `Payload/`), Windows zip,
      macOS dmg (`codesign --force --deep --sign -`) and Linux tar.gz.

**Tests:** `test/tool/check_imports_test.dart`: a file in `lib/ui` importing `lib/phone` fails; a clean
tree passes. `rust/engine/tests/version.rs`: `--version` prints the version.
**Done when:** both workflows are green and the app opens from each build.

### [x] F2: Models, commands and messages

**Files:** `lib/core/{models,commands,failure,core_api,store}.dart`, `rust/core/src/{message,model}.rs`,
`test/core/{models,commands,store}_test.dart`, `test/fixtures/*.json`
**Needs:** F1
**Gives:** everything under "CoreApi" and "Messages" in the architecture, in Dart and Rust, plus:

```dart
class Deck { int rev; List<DeckPage> pages; bool followApp; }
class DeckPage { String id; String name; String? app; List<DeckButton> buttons; }
class DeckButton { String id; String label; String icon; String? picture; String color; DeckFace? alt;
  List<DeckStep> tap; List<DeckStep> hold; List<DeckButton>? folder; bool slider; bool scriptAllowed; }
class DeckStep { String kind; Map<String, Object?> args; }
class Preset { String id; String name; String icon; String color; bool builtIn; List<PresetRole> roles; String? nfc; }
class PresetRole { RoleId role; Map<String, Object?> settings; }
class JsonStore { JsonStore(File f); Future<Map<String, Object?>?> read(); Future<void> write(Map<String, Object?> v); }
```

`DeckStep.kind` is one of `keys {codes}`, `text {s}`, `app {path,name}`, `website {url}`, `file {path}`,
`media {k}`, `volume {to|by}`, `sound {path,volume}`, `wait {ms}`, `window {place}`, `lock`, `sleep`,
`obs {do,name}`, `script {path,args}`.

- [x] One JSON fixture per message and command in `test/fixtures`. The same files are read by Dart and
      Rust tests, so the two sides cannot drift apart.

**Tests:** every fixture decodes and encodes to the same JSON in both languages; an unknown tag decodes
to `Unknown` and an unknown field is ignored; `JsonStore.write` leaves the old file whole if it is
stopped before the rename; a broken file is renamed to `.broken` and `read` gives null.
**Leave alone:** screens.

### [x] F3: App frame and FakeCore

**Files:** `lib/app/{app,router,boot}.dart`, `lib/core/fake_core.dart`, `lib/ui/` (empty parts file),
`test/support/{shots,pump}.dart`, `test/app/{router,fake_core}_test.dart`
**Needs:** F2
**Gives:**

```dart
Future<CoreApi> bootCore();       // YFPH_FAKE=1 → FakeCore; phone → RealCore; computer → EngineCore
class FakeCore implements CoreApi { FakeCore({CoreState? start}); static CoreState connected(); static CoreState empty(); }
Future<void> pumpScreen(WidgetTester t, Widget screen, {CoreApi? core, Size size = const Size(390, 844), bool dark = false, double text = 1});
Future<void> shoot(WidgetTester t, String name, Widget screen, {CoreApi? core, Size size});  // build/shots/<name>-<light|dark>.png
```

Routes: `/welcome /pair /home /roles /presets /presets/:id /meeting /camera /camera/look /mic /touchpad
/keyboard /deck /deck/:id /slides /devices /settings`, and on computers `/desk/{home,cameras,sound,deck,
input,settings} /desk/pair`. From 860 wide on a computer, the desk pages show inside `YfShell`.

- [x] `FakeCore` holds the prototype's story: "Desk PC" connected, "MacBook" and "Linux box", "Old phone"
      and "iPad", webcam and mic on, the prototype's deck and presets, moving levels, a drawn preview.
      Every command changes the state the way the real one would, after 200 ms.
- [x] `shoot` loads the kit fonts the way `packages/yf_kit/test/kit_test.dart` does, and writes light and
      dark pictures at double size.

**Tests:** no devices opens `/welcome`; a trusted device opens `/home`; every route builds without an
error on 320×568, 390×844, 1024×768 and 1280×800; `StopAll` turns every role off.
**Done when:** `YFPH_FAKE=1 flutter run` shows placeholder pages for every route.


---

## L: link

### [x] L1: Keys, trust and offers

**Files:** `rust/core/src/{identity,trust,offer,error}.rs`
**Needs:** F2
**Gives:**

```rust
impl Identity { pub fn load_or_create(dir: &Path) -> Result<Identity, CoreError>; pub fn from_key(key: [u8; 32], me: Me) -> Identity; pub fn public(&self) -> [u8; 32]; }
impl TrustStore { pub fn open(dir: &Path) -> Result<Self, CoreError>; pub fn add(&self, t: Trusted); pub fn get(&self, id: &DeviceId) -> Option<Trusted>; pub fn by_key(&self, key: &[u8; 32]) -> Option<Trusted>; pub fn remove(&self, id: &DeviceId) -> bool; pub fn list(&self) -> Vec<Trusted>; }
impl Offer { pub fn new(me: &Me, public: [u8; 32], addrs: Vec<IpAddr>, port: u16, now: u64) -> Offer; pub fn link(&self) -> String; pub fn parse(link: &str, now: u64) -> Result<Offer, CoreError>; pub fn code(&self) -> &str; }
```

- [x] `code` comes from the system's random source and is evenly spread over 000000 to 999999.
- [x] `addrs`: every IPv4 and non-link-local IPv6 address of cards that are up, private networks first,
      at most 6.

**Tests:** an offer survives `link` then `parse`; an expired one gives `old_code`; `https://example.com`
gives `not_ours`; the QR text is under 500 characters with 6 addresses; `identity.key` has mode 0600 on
Unix; the key stays the same after reopening; `Debug` of `Offer` and `Identity` shows no secret.

### [x] L2: Frames, handshakes and Hub

**Files:** `rust/core/src/{wire,handshake,link,hub}.rs`, `rust/core/tests/link.rs`
**Needs:** L1
**Gives:** `Hub` as in the architecture. `HubConfig { dir, me, key: Option<[u8;32]>, port: Option<u16>, ask: bool }`

- [x] Start from `reference/pairing/src/lib.rs`.
- [x] Each link has one task that reads and one that writes. `send` never waits; if 512 messages are
      queued, the link closes with `link_lost`.
- [x] Handshakes stop after 10 seconds. At most 8 unfinished connections at once.

**Tests** (two `Hub`s on loopback): QR pairs and both trust each other; the right code pairs; a wrong one
gives `wrong_code`, and after three the code is new; an offer works once; an expired one is refused; a
known device reconnects without an offer; an unknown key in `link` mode is closed; a 1 MiB message
arrives whole; a 5 MiB one closes the link; random bytes to the port never crash it; `forget` closes the
link and the other side gets `bye` with `forgotten`.

### [x] L3: Finding each other and coming back

**Files:** `rust/engine/src/discovery.rs`, `rust/core/src/reconnect.rs`, `lib/core/discovery.dart`
**Needs:** L2
**Gives:** `Announcer::start(me, port) / set_session(Option<&str>)`; `Reconnector::kick()`;
`Stream<List<FoundDevice>> browse()`

- [x] Timings are the ones under "The link". `kick` tries at once and starts the delays again.
- [x] Try all known addresses at the same time, 150 ms apart, and keep the first that finishes the
      handshake.

**Tests** (fake clock): the delays are 0, 0.5, 1, 2, 4, 5, 5; `kick` in the middle connects at once; with
one dead address and one good one it connects in under a second; a card that appears later is added
to the announcement.
**Done when:** turning Wi-Fi off and on reconnects within 3 seconds, on Android and iPhone.

### [x] L4: Engine, its window and the phone bridge

**Files:** `rust/engine/src/{main,ipc,session}.rs`, `rust/bridge/src/api.rs`,
`lib/core/{real_core,engine_core,decoder}.dart`
**Needs:** L2, F3
**Gives:** `RealCore` and `EngineCore`; `Session`, which owns roles and turns commands into messages

- [x] Follow "Engine and its window" and "Phones: bridge" exactly.
- [x] `yfph-engine check` prints one line for each ability.
- [x] `boot.dart` starts the engine, waits up to 5 seconds for `engine.json`, and shows `engine_down` with
      a Try again button if it does not come.

**Tests:** a client without the token is cut off; two clients both get state; state after a command
arrives within 200 ms; killing the engine makes `EngineCore` start it again, and the fourth crash in a
minute gives `engine_down`; the decoder reads every fixture from F2.
**Done when:** a phone and a computer pair through the placeholder pages and see each other.

### [x] L5: Roles

**Files:** `rust/engine/src/session.rs`, `rust/core/src/roles.rs`, `lib/core/role_driver.dart`
**Needs:** L4
**Gives:** `abstract interface class RoleDriver { RoleId get role; Future<void> start(Map<String, Object?> s); Future<void> change(Map<String, Object?> s); Future<void> stop(); }`
and `void addDriver(RoleDriver d)` on `RealCore`

- [x] States go off → starting → on, and paused, failed or off. Starting longer than 10 seconds fails.
- [x] Either side can start or stop. On the phone, starting camera or mic from the computer while the app
      is closed shows a notification to tap (Android) or fails with "Open yfph on your iPhone".
- [x] Two computers never get the same phone at once: `UseDevice` sends `bye switched` to the first.

**Tests:** start from each side; stop during starting ends off; `StopAll` stops the roles of every phone;
a lost link gives `paused`, and the role is on again after it returns; a driver that throws gives
`failed` with its code.


---

## C: control

### [x] C1: Pointer and keys on three systems

**Files:** `rust/engine/src/input/{mod,keymap,windows,macos,linux}.rs`, `rust/engine/tests/input.rs`
**Needs:** L5
**Gives:** `InputSink` and `pub fn system_input() -> Result<Box<dyn InputSink>, CoreError>`; `RecordingInput`

- [x] `keymap` maps USB HID usages to Windows scan codes, macOS key codes and evdev keys, for letters,
      digits, punctuation, F1 to F24, arrows, editing keys, numpad, modifiers and media keys.
- [x] Fractions of a pixel are carried over, never lost. Scrolling is smooth: Windows in 1/120 steps, Linux
      with `REL_WHEEL_HI_RES`, macOS in pixels.
- [x] macOS sends drag events, not moves, while a button is held, and counts double and triple clicks.
- [x] When a link closes or a role stops, `release_all` runs.

**Tests:** ten moves of 0.3 add up to 3; every HID usage in the list has a mapping on each system; a
closed link with Shift and the left button held releases both; `in.*` without the role on does nothing.
**Done when:** on each system: move, drag a window, select text with double click, scroll a long page,
press Ctrl or Cmd + C.

### [x] C2: Typing

**Files:** `rust/engine/src/input/text*.rs`, `lib/core/type_sync.dart`, `test/core/type_sync_test.dart`
**Needs:** C1
**Gives:** `class TypeSync { ({int back, String text})? change(String before, String after); }`

- [x] The phone keeps a hidden text field and sends only the difference: how many characters to delete, then
      the new text. Characters are counted the way the person sees them (grapheme clusters).
- [x] Linux: letters through the current layout; anything else is pasted as the architecture says.

**Tests:** typing, autocorrect that rewrites the last word, voice typing that adds a sentence, deleting
an emoji with a skin tone, Hindi, Arabic and Japanese typing in progress: applying all changes gives
the same text; 40 characters in one second arrive in order.
**Done when:** "Café ☕ नमस्ते" arrives whole in a browser and an editor on each system.

### [x] C3: Touchpad gestures

**Files:** `lib/core/gestures.dart`, `assets/gestures.json`, `test/core/gestures_test.dart`
**Needs:** F3
**Gives:** `class Gestures { Gestures(void Function(InputEvent) send, {required TouchpadSettings settings}); void down(int id, Offset p, Duration t); void move(int id, Offset p, Duration t); void up(int id, Duration t); void cancel(); }`

- [x] Tap: under 180 ms and under 10 px. Tap then down again within 250 ms: drag until lifted. Two-finger
      tap: right click. Two fingers moving together: scroll, with a glide after letting go. Two fingers apart
      or together by more than 24 px: zoom. Three fingers left or right: switch app, up: all windows.
      Four fingers: show desktop. The keys for these per system are in `assets/gestures.json`.
- [x] Speed curve: slow movement 1:1, up to 3 times at 1200 px a second, times the speed setting.
- [x] A resting thumb in the bottom 15% that does not move is ignored.

**Tests:** one per line above, with exact times and positions, plus: a cancelled touch releases the
button; two fingers landing 60 ms apart still scroll.

### [x] C4: App in front, shortcuts and setup

**Files:** `rust/engine/src/apps/{mod,front,shortcuts}.rs`, `rust/engine/src/setup/{mod,input,vcam,vmic}.rs`,
`assets/shortcuts.json`
**Needs:** L4
**Gives:** `FrontApp { id, name }` watched twice a second; `Shortcuts::for_app(id) -> Option<&AppShortcuts>`;
the `Setup` trait with `input`, `camera`, `mic`

- [x] `shortcuts.json` per app and system: `mute`, `video`, `hand`, `leave`, and up to 12 named keys. Fill in
      Zoom, Teams, Meet (by window title), Discord, Slack, Chrome, Firefox, Edge, Safari, VS Code,
      Photoshop, Krita, DaVinci Resolve, PowerPoint, Keynote and LibreOffice Impress. Copy each key from the
      maker's own help page and put that page's address in the file.
- [x] The camera and mic setups do what M1 and M2 found to work. Until those are written, they report
      `needs_setup`.
- [x] Setup on Linux writes the files the architecture names through one `pkexec` call, so there is one
      password question. `undo` removes exactly those files.

**Tests:** the JSON matches its schema and every key exists in `keymap`; a setup that is refused reports
`needs_setup`, not success; `undo` after `run` leaves no file behind (in a fake root folder).

### [x] C5: Deck, presets and slides

**Files:** `rust/engine/src/deck/{mod,run,obs,window}.rs`, `lib/core/presets.dart`, `assets/{deck,presets}.json`
**Needs:** C1, C4
**Gives:** `DeckRunner::run(&self, button: &str, long: bool)`; `class PresetRunner { Future<void> start(Preset p); Future<void> stop(); }`

- [x] Steps run in order. Pressing the same button again while it runs stops it. A failing step stops the
      rest and tells the phone which step and why.
- [x] The computer owns the deck. A `deck.put` with an old `rev` is refused and the new deck is sent back.
- [x] Two-state buttons follow the real state for mute, OBS live and OBS scene.
- [x] Scripts run only if `scriptAllowed` was set on the computer itself. `deck.put` from a phone can never
      set it, and changing a script's path clears it.
- [x] Presets start their roles together. If one fails, the others stay on and the failure is shown. A
      preset's roles stop with it, except those that were on before.
- [x] Slides sends the keys of the app in front: next, back, black, white, start, end.

**Tests:** `keys, wait 300, text` runs in order and in time; the second press stops; an old `rev` is
refused; a phone cannot allow a script; Meeting with a refused camera still starts the mic; stopping a
preset leaves the touchpad on if it was on before.


---

## M: camera and mic

### [x] M1: Proof of the virtual camera

**Files:** `rust/engine/examples/vcam_proof.rs`, `native/windows/vcam/`, `docs/findings.md`
**Needs:** F1
**Gives:** a list of facts for each system, and a program that shows a moving picture with a counter as
"yfph Camera"

- [x] Windows 11: the library, its registration, the pipe and the still picture. Try Windows Camera,
      Chrome, Zoom, Teams, Discord and OBS.
- [x] Linux: `v4l2loopback` with and without `exclusive_caps=1`. Try Chrome, Firefox, OBS and one
      Flatpak app, on PipeWire.
- [x] macOS: sending into OBS's camera with OBS closed. Try FaceTime, Chrome, Zoom and Safari.

**Done when:** `findings.md` says for each app: seen, picture right, colours right, size and frames per
second, and what happens when the program stops. If a way does not work, it names the next one tried.

### [x] M2: Proof of the virtual mic

**Files:** `rust/engine/examples/vmic_proof.rs`, `native/macos/vmic/`, `docs/findings.md`
**Needs:** F1
**Gives:** a list of facts, and a program that plays a 440 Hz tone as "yfph Mic"

- [x] Linux: the two `pactl` modules. macOS: the plug-in, installed and removed without restarting the
      computer. Windows: VB-CABLE; and VirtualDrivers' Virtual-Audio-Driver on a PC with Secure Boot on.
- [x] Record the tone in Chrome, Zoom and Discord. Measure the delay from `push` to the recording.

**Done when:** the list has one working way for each system, and the delay is under 40 ms or explained.

### [x] M3: Streams

**Files:** `lib/media/rtc_session.dart`, `rust/engine/src/media/rtc.rs`, `rust/engine/tests/rtc.rs`
**Needs:** L5
**Gives:**

```dart
class RtcSender { RtcSender(CoreApi core, String stream); Future<void> start(MediaStreamTrack t, {required int maxBitrate}); Future<void> replace(MediaStreamTrack t); Future<void> stop(); }
```
```rust
impl Receiver { pub fn new(stream: &str, out: mpsc::Sender<Message>) -> Result<Self, MediaError>; pub fn on_message(&mut self, m: &Message); pub fn video(&self) -> watch::Receiver<Option<Arc<Frame>>>; pub fn audio(&self) -> rtrb::Consumer<f32>; pub fn stats(&self) -> StreamStats; }
```

- [x] Follow "Media" in the architecture. If the connection is lost, the sender makes a new offer with an
      ICE restart.
- [x] `StreamStats` has size, frames per second, delay and lost packets, once a second.

**Tests:** a sender and a receiver in one process: 100 numbered pictures arrive in order, the newest wins
when reading slowly; ICE that comes before the answer is kept and used; `stop` frees everything (run it
50 times and memory stays level).

### [x] M4: Webcam, phone to virtual camera

**Files:** `lib/media/camera_sender.dart`, `rust/engine/src/vcam/{mod,windows,macos,linux}.rs`,
`rust/engine/src/media/framing.rs`
**Needs:** M1, M3
**Gives:** `CameraSender implements RoleDriver`; `pub fn system_vcam(size: (u32, u32), fps: u32) -> Result<Box<dyn VCam>, VCamError>`;
`fn place(src: Size, rotation: u16, out: Size, crop: Option<Rect>) -> Placement`

- [x] Lens, zoom, torch, tap to focus and lock use `Helper` in `flutter_webrtc`. Offer only what the
      camera reports.
- [x] The virtual camera's size is fixed when it starts. Other shapes are fitted inside it: filled to the
      edges when the phone is sideways, with a blurred copy at the sides when upright.
- [x] With no picture for 2 seconds, push the "reconnecting" picture at 5 a second.

**Tests:** `place` for 16:9, 4:3 and 9:16 in all four rotations gives exact rectangles; the output size
never changes in a run with rotation, lens change and reconnect; no picture for 2 s gives the still one.
**Done when:** a 10-minute call at 1080p30 on each system, with the delay measured by filming a clock.

### [x] M5: Camera look

**Files:** `rust/engine/src/media/fx/{mod,segment,blend,filters,follow}.rs`, `assets/models/`, `assets/backgrounds/`
**Needs:** M4
**Gives:** `Fx::new(models: &Path) -> Result<Fx, FxError>; fn apply(&mut self, f: &mut Frame, s: &CameraLook) -> FxTime`

- [x] Person cut-out: the MediaPipe selfie model for wide pictures (256×144, Apache 2.0) with ONNX
      Runtime through `ort`. Smooth the mask over time and soften its edge.
- [x] Blur works on a quarter-size copy. Filters are colour tables. Follow finds the face 5 times a second
      and moves the crop slowly, never beyond 2 times zoom.
- [x] If a picture takes more than 25 ms on average for 3 seconds, lower the blur quality first, then the
      size, and tell the page.
- [x] Six background pictures that are ours or CC0, with their source in `assets/backgrounds/SOURCES.md`.

**Tests:** with everything off, the output equals the input byte for byte; a drawn test person keeps their
pixels and the rest is blurred; follow never moves more than 2% of the width per picture; 1080p with
blur stays under 25 ms in a release build on the CI machine or the number is written in `findings.md`.

### [x] M6: Mic, phone to virtual mic

**Files:** `lib/media/mic_sender.dart`, `rust/engine/src/media/voice.rs`, `rust/engine/src/vmic/{mod,windows,macos,linux}.rs`
**Needs:** M2, M3
**Gives:** `MicSender implements RoleDriver`; `VoiceChain::new() / set(&MicSettings) / process(&mut self, block: &mut [f32; 480])`;
`pub fn system_vmic() -> Result<Box<dyn VMic>, VMicError>`

- [x] Order as in "Mic path". The buffer before the virtual mic aims at 20 ms and is kept there by
      resampling a little, so hours-long calls never drift.
- [x] Mute stops the sound on the phone, so nothing is sent. Muting and unmuting fade over 5 ms.
- [x] "When I speak" opens within 20 ms of speech and closes 400 ms after it. Push to talk also works from the
      computer's hotkey.
- [x] "Hear myself" plays on the phone's headphones only, never on its speaker.

**Tests:** a silent block stays silent; a 1 kHz tone with white noise gains at least 10 dB of signal to
noise; no output above 0.98; steady volume brings −30 and −6 dB speech within 4 dB of each other; one
hour of samples with a clock 100 parts per million fast keeps the buffer between 10 and 40 ms.
**Done when:** a 30-minute call on each system without a click or a growing delay.

### [x] M7: Pictures and levels in the window

**Files:** `rust/engine/src/media/preview.rs`, `lib/media/preview.dart`, `lib/media/camera_view.dart`
**Needs:** M4, L4
**Gives:** `class CameraView extends StatelessWidget { const CameraView({required String deviceId, BoxFit fit}); }`

**Tests:** at most 15 pictures a second and 640 wide; none is sent when no page watches; a slow window
skips pictures and never falls behind; `CameraView` shows a still state when nothing arrives for 2 s.

### [x] M8: Heat, battery and the background

**Files:** `lib/media/{care,background}.dart`, `android/` service and permissions, `ios/Runner/Info.plist`
**Needs:** M4, M6
**Gives:** `class Care { CareLevel level(int battery, bool charging, bool hot); }` with `normal`, `save`, `cool`

- [x] `save` (battery under 20% and not charging): 720p30. `cool` (the system says the phone is hot): 720p24
      and torch off. The page says so in one line. It goes back up after 2 minutes of normal.
- [x] Android service and iOS background mode as in the architecture. A phone call pauses the mic, and it
      comes back after.

**Tests:** the three levels; no flipping when the battery moves between 19 and 21.
**Done when:** an hour of webcam on a charger, on one Android phone and one iPhone, without stopping.


---

## S: core screens

For every S task: the picture of the same name in `prototype/screens/` is the goal, and the
spec says what each control does. Use `shoot` for light and dark, and also test 320 wide, 1.6 text size,
and the loading, empty, error and not-connected states. **Files:** `lib/phone/<name>/` or
`lib/desk/<name>/`, and the matching test folder. **Needs:** F3, except where noted.

**Tests for every S task:** each control sends the right command to a recording core; each error code the
page can meet shows its message and fix; no overflow at 320 wide and 1.6 text; every tappable thing has a
label and is at least 44 by 44.

### [x] S1: Shared parts
`lib/ui/{mute_button,role_card,preset_tile,device_card,qr_card,key_row,failure_card,ask_sheet}.dart`.
**Gives:** `MuteButton(muted:, enabled:, onTap:)`, `RoleCard(role:, status:, onTap:)`,
`PresetTile(preset:, running:, onTap:, onLongPress:)`, `DeviceCard(device:, roles:, onTap:)`,
`QrCard(offer:)`, `FailureCard(failure:, onFix:)`, `Future<bool> ask(context, {title, detail, yes})`.
One picture shows all of them in every state.

### [x] S2: Main and Pair
Scan needs the camera permission sentence first. The six digits fill boxes, accept paste, and send by
themselves at the sixth. The success moment: the tide fills the card, then Home.

### [x] S3: Home, Roles, Devices
Home's grid is generated from `Device.can` in the prototype's order. Search in Roles finds "camera",
"webcam" and "video" alike: keep search words with each role in `lib/ui/roles.dart`.

### [x] S4: Camera and CameraLook
The picture is the phone's own camera; the look is applied on the computer, so CameraLook
shows the computer's picture when connected. The screen dims after 60 seconds. Leaving the page keeps
the camera on, and Home shows it.

### [x] S5: Mic
Muted and live must be told apart from two metres away: colour, icon and word all change. Push to talk:
hold the big button.

### [x] S6: Touchpad and Keyboard
**Needs:** C3, and `TypeSync` from C2. System back and edge swipes must not fire from inside the pad. The
keys repeat after 400 ms, 25 a second. Sideways: touchpad beside keys on tablets.

### [x] S7: Deck and DeckEdit
Drag to reorder, with an undo toast after deleting. The icon picker searches 1,500 icons without a
stutter. Step editor: one row for each step, tap to change, drag to order.

### [x] S8: Slides
The Next button is most of the screen. Volume keys work while the page is open. The timer keeps running
when the page is left.

### [x] S9: Presets, PresetEdit, Meeting
Meeting works with one thumb. If the call app is unknown, Raise hand and Leave call are hidden and the
mute button grows.

### [x] S10: Settings and help
Every row in the picture. Help is `assets/help.json`: problem, system, steps, and the
`SetupItem` whose button to show. Backup writes one `.yfph` file, a zip of the JSON files and pictures,
without keys or trusted devices.

### [x] S11: Computer frame, first start and tray
PCPair, `YfShell` with all its pages, the phones at the bottom, the tray menu, start with the
computer, and remembering the window's place. **Tests also:** closing the window keeps the app in the tray
and says so once; a second start of the app shows the first one's window.

### [x] S12: PCHome, PCCameras, PCSound
**Needs:** M7 for the live picture; use `FakeCore` until then. A virtual camera or mic that needs setup shows
its card at the top of the page, with the Set up button and then the test.

### [x] S13: PCDeck and PCInput
Drag and drop between the grid, folders and steps, and everything also by keyboard. A hotkey field
records the next keys, and says when another app has that hotkey.


---

## A: sound

### [x] A1: Voice changer
**Files:** `rust/engine/src/media/voicefx.rs`, `assets/voices.json`, `lib/phone/voice/`
**Gives:** `VoiceFx::new() / set(&Voice) / process(&mut self, &mut [f32; 480])`;
`Voice { id, name, icon, pitch: f32, size: f32, echo: f32, grit: f32, ring_hz: f32, band: Option<(f32, f32)> }`
- [x] Pitch from −12 to +12 half tones with `signalsmith-stretch`; size moves the formants by itself.
      Echo, grit (soft clipping), ring modulation for Robot and Alien, a band filter for Radio, Phone and
      Old film, snap to notes for Tune.
- [x] The twelve voices of the picture in `voices.json`. "Hear it first" records 4 seconds and plays it
      changed. "Save as mine" keeps up to 30.
**Tests:** +12 turns 200 Hz into 400 Hz within 1%; "Me" leaves samples unchanged; changing voices while
talking makes no jump above 0.1; the added delay is under 30 ms.

### [x] A2: Soundboard
**Files:** `rust/engine/src/media/clips.rs`, `lib/phone/soundboard/`, `assets/sounds/` with `SOURCES.md`
**Gives:** `Clips::play(id) / stop_all() / mix(&mut self, voice: &mut [f32; 480], me: &mut [f32; 480])`;
commands `PlayClip(id)`, `StopClips`, `SaveClips(pages)`
- [x] WAV, MP3, OGG, FLAC and M4A, at most 5 minutes each. Clips live on the computer. Two volumes: in the
      call, and for me. Voice goes down by 12 dB while a clip plays, if chosen.
- [x] The built-in clips are ours or CC0.
**Tests:** a clip reaches both mixes at their volumes; eight at once never exceed 0.98; stop fades in 30 ms;
an unreadable file gives a plain message and no silence bug.

### [x] A3: PC sound on the phone, and the phone's sound on the PC
**Files:** `rust/engine/src/media/loopback/{mod,windows,macos,linux}.rs`, `lib/media/sound_player.dart`, `lib/phone/sound/`
**Gives:** `pub fn system_loopback() -> Result<Box<dyn Loopback>, MediaError>`; roles `pcSound`, `phoneSound`; stream `pcsound`
- [x] Windows WASAPI loopback, macOS ScreenCaptureKit audio, Linux monitor source. 48 kHz stereo Opus at 160
      kbit/s. "PC stays silent" mutes the speakers and puts the old volume back after, also after a crash.
- [x] Phone sound on Android uses playback capture with its permission question; apps that forbid it are
      silent, and the page says so. iPhone cannot do this, so it is hidden there.
**Tests:** a stereo test keeps left and right; the old volume is restored after a killed engine; with mic and
phone speaker both on, the page offers headphones.

### [x] A4: Mixer
**Files:** `rust/engine/src/apps/mixer/{mod,windows,linux}.rs`, `lib/desk/sound/`
**Gives:** `Mixer::list() -> Vec<AppVolume { id, name, icon, volume, muted }>; set(id, volume, muted)`; message `mixer`
- [x] Windows audio sessions; PulseAudio and PipeWire streams. macOS has no free way to set one app's volume,
      so it shows the main volume only and says why.
- [x] A second phone can be a guest mic: both go into yfph Mic, each with its own level and mute.
**Tests:** a program that starts making sound appears within a second and leaves within 5; dragging sends
at most 20 changes a second.


---

## V: more cameras

### [x] V1: Several cameras
**Files:** `rust/engine/src/media/director.rs`, `lib/phone/multicam/`, `lib/desk/cameras/`
**Gives:** `Director::set_sources / cut(id) / set_pip(Option<Pip>) / set_auto(bool) / frame() -> Arc<Frame>`
- [x] Sources: every phone camera, plus the PC screen. Only the chosen camera and the small one run at full
      quality; the others send 360p at 10 a second for the tiles.
- [x] Fade in 300 ms. Auto cut waits until one mic is louder than the others for 1.2 s, and stays at least 4 s.
**Tests:** the output size is fixed; a source that vanishes cuts to the next one; auto cut does not jump
between two people who talk at once.

### [x] V2: Teleprompter
**Files:** `lib/phone/prompter/`, `lib/core/prompter.dart`
**Gives:** `class PrompterScroll { double position(Duration t); void hear(double level); }`
- [x] Text from typing, paste or a `.txt` file. Speed, size, mirror. "Scroll with my voice" moves only while
      the person talks, from the mic level. It sits next to the lens over the camera.
**Tests:** speed in lines per minute; stops within 400 ms of silence; the place is kept when turning the phone.

### [x] V3: Webcam on Windows 10
**Files:** `native/windows/vcam10/`, `rust/engine/src/vcam/windows10.rs`
- [x] A DirectShow filter based on [softcam](https://github.com/tshino/softcam) (MIT), 64-bit and 32-bit,
      registered by the installer. Chosen by the Windows build number: 22000 and up uses the way from M4.
**Tests:** the choice for builds 19045, 22000 and 26100. **Done when:** Chrome, Zoom and Discord on Windows 10
show it; `findings.md` lists apps that do not see this older kind.


### [x] V4: Tracking and avatar
**Files:** `rust/engine/src/avatar/`, `rust/engine/src/features/avatar.rs`, `lib/phone/avatar/`
**Gives:** `Eyes::see(&Frame, Parts) -> Option<Pose>`; VMC over UDP to 127.0.0.1:39539
- [x] MediaPipe face, hand and body models (Apache 2.0) through `rten`. VRM models drawn by the processor. Two simple
      avatars that are ours, plus import. Also in CameraLook: skin smooth, face light, look at the lens, gesture zoom.
**Tests:** a neutral face gives values under 0.1; VMC messages match the protocol's own examples; a broken VRM gives a message.

---

## G: games and presenting

### [x] G1: Gamepad
**Files:** `rust/engine/src/gamepad/{mod,windows,linux,keys}.rs`, `lib/phone/gamepad/`, `lib/media/pad_sender.dart`
**Gives:** `PadState { buttons: u32, lx, ly, rx, ry: i16, lt, rt: u8 }`; `trait Pad { fn set(&mut self, s: &PadState); fn rumble(&self) -> watch::Receiver<(u8, u8)>; }`
- [x] Sent over a WebRTC data channel, unordered and without resending: a counter and the whole state, 125 times
      a second while something changes, 10 times a second otherwise. Older states are dropped.
- [x] Windows through ViGEmBus (the setup helper links to its 1.22.0 release), Linux through `uinput`, macOS
      through a key and mouse map only.
- [x] Sticks appear where the thumb lands. Dead zone 8%. Vibration from the game reaches the phone.
**Tests:** late states are ignored; no message for 500 ms centres and releases all; the button bits match the
Xbox layout; the key map holds and releases.
**Done when:** a gamepad test page in the browser and one Steam game see it on Windows and Linux.

### [x] G2: Tilt, wheel and layouts
**Files:** `lib/core/pad/{tilt,layout}.dart`, `assets/layouts/*.json`, `lib/phone/{wheel,layouts}/`
**Gives:** `class PadLayout { String id; String name; List<PadPart> parts; }`,
`class PadPart { String kind; Rect at; Map<String, Object?> args; }`, `class Tilt { Offset aim(GyroscopeEvent e); double steer(AccelerometerEvent e); }`
- [x] Layouts: Gamepad, Wheel, Flight, Arcade, Dance, One hand. Editing moves and sizes parts on an 8 px grid,
      minimum 44 px. Sharing makes a QR with the layout in it.
**Tests:** every built-in layout fits 568×320 to 1024×768 without overlap; steering is 0 in the resting hold
and ±1 at the chosen angle; a shared QR gives the same layout; a broken one gives a plain message.

### [x] G3: Air mouse, laser and slide extras
**Files:** `lib/core/air_mouse.dart`, `rust/engine/src/overlay/{mod,windows,macos,linux}.rs`, `rust/engine/src/apps/slides/`, `lib/phone/slides/`
**Gives:** `Overlay::show(OverlayKind::{Laser, Spotlight, Magnify, Ink}) / move_to / clear`; `SlideInfo { number, count, title, notes }`
- [x] A see-through window above everything that lets clicks pass. Where a Linux desktop cannot do this, those
      tabs are hidden.
- [x] Slide number and notes from PowerPoint (COM on Windows, AppleScript on Mac) and Keynote. In other apps
      those cards are hidden.
**Tests:** holding still for 300 ms stops the air mouse; hand shake under 0.5° a second is ignored; the overlay
leaves when the role stops or the link drops.

### [x] G4: Party mode
**Files:** `rust/engine/src/party/`, `web/party/` (one page, no framework), `lib/phone/party/`
**Gives:** a small web server on the local network, only while Party is on: `GET /` the page, a WebSocket at `/play?k=<key>`
- [x] The QR holds a new 16-byte key each time. Wrong or missing key: closed. At most 8 players; the host can
      remove one. Browsers on plain `http` have no tilt, so that option is hidden there.
- [x] Gamepad, two buttons, buzzer (locks after the first press, decided by arrival at the computer) and a
      drawing pad.
**Tests:** no key, no entry; a player who reloads keeps their number; two buzzes 5 ms apart give one winner;
stopping Party closes the port.


---

## K: cable, Bluetooth and tools

### [x] K1: Cable
**Files:** `rust/engine/src/usb/{mod,android,apple}.rs`, `lib/phone/pair/`
- [x] First, USB network sharing: when the phone shares its network over the cable, the normal link works over
      it. Prefer that address and show "USB".
- [x] Then Android with USB debugging on: `adb_client` opens a reverse tunnel for the link. iPhone: `idevice`
      reaches the phone through the system's own USB service. Video over these tunnels uses WebRTC's TCP
      candidates through a second forwarded port.
- [x] Write in `findings.md` which way works with each phone and system, and offer only those.
**Tests:** choosing between Wi-Fi and cable; pulling the cable moves to Wi-Fi within 3 seconds with the webcam on.

### [x] K2: No-install Bluetooth mode
**Files:** `android/app/src/main/kotlin/.../HidBridge.kt`, `lib/core/bluetooth_keyboard.dart`, `lib/phone/bluetooth/`
**Gives:** `class BluetoothKeyboard { Future<bool> supported(); Future<void> show(String name); Stream<HidLink> get links; void send(InputEvent e); }`
- [x] `BluetoothHidDevice`, Android 9 and up, with keyboard, mouse, media and gamepad reports. If the phone
      maker switched it off, the page says "Your phone's maker turned this off".
- [x] Touchpad, Keyboard, media, Slides and Gamepad send here when a Bluetooth device is the active one.
**Tests:** report bytes for "A", Shift+Tab, a move of −5,3 and volume up; text with characters outside the US
layout tells the person which ones cannot be typed.

### [x] K3: Jog, Stats and power
**Files:** `lib/phone/{jog,stats}/`, `rust/engine/src/stats/`, `rust/engine/src/apps/power.rs`
**Gives:** `Stats { cpu, gpu: Option, memory, temp: Option, net, disk, top: Vec<..> }` each second while watched; commands
`Power(lock|sleep|restart|shut_down, in_seconds)`, `WakeDevice(id)`
- [x] Values a system does not give are hidden. Restart and shut down ask first and can be cancelled for 10
      seconds. Wake sends a Wake-on-LAN packet to the saved network address.
- [x] Lock when I walk away: the phone's Bluetooth signal is weak for 20 seconds, or it left. Unlock from the
      phone: only where the system has a safe way (Linux `loginctl unlock-session`), after a fingerprint; hidden
      elsewhere. Never store the computer's password.
**Tests:** a missing GPU hides its tile; cancel works; the wake packet has the right 102 bytes; the wheel gives a
tick every 15°, and faster turns move more frames.

### [x] K4: Command line
**Files:** `rust/engine/src/cli.rs`
**Gives:** `yfph start|stop <role>`, `yfph preset <name>`, `yfph mute [--toggle|--on|--off]`, `yfph deck <button>`,
`yfph status [--json]`, `yfph check`
**Tests:** each command against a running engine; exit code 0 for done, 1 for failed, 2 for wrong use, 3 when yfph
is not running; names match without regard to capitals, and two matches list both.

---

## D: screens and drawing

### [x] D1: Proof of virtual monitors
**Files:** `rust/engine/examples/screen_proof.rs`, `rust/engine/src/vscreen/{mod,windows,macos,linux}.rs`
**Gives:** `trait VScreens { fn add(&mut self, s: ScreenSpec) -> Result<ScreenId, VScreenError>; fn change(..); fn remove(..); }`,
`ScreenSpec { width, height, hz, scale, name }`
- [x] Windows: the signed Virtual-Display-Driver (MIT), installed by the setup helper. macOS: `CGVirtualDisplay`,
      looked up at run time so that a system without it says "not supported". Linux: Hyprland `hyprctl output
      create headless`, Sway `create_output`, and the screen-sharing portal's VIRTUAL source on GNOME and KDE.
      X11 and others: mirror only.
- [x] Monitors are removed on stop, on quit and by the next start after a crash.
**Done when:** `findings.md` has a list of systems and desktops: works, sizes, frames per second.

### [x] D2: Capture and sending
**Files:** `rust/engine/src/media/screen/{mod,windows,macos,linux}.rs`, `rust/engine/src/media/screen_sender.rs`
**Gives:** `ScreenSource::{Monitor(id), Window(id)}`; `ScreenSender::start(source, to, quality)`; stream `screen`
- [x] Windows Graphics Capture, ScreenCaptureKit, and PipeWire through the portal, which remembers its permission.
      Send only changed pictures. Sharpness sets the bitrate from 4 to 40 Mbit/s, smoothness from 15 to 60 a
      second. A still picture is sent once more at full quality after 300 ms.
- [x] Several screens at once, each its own stream.
**Tests:** a still source sends under 50 kbit/s; the cursor is drawn; a closed window stops the stream with a message.

### [x] D3: Second screen on the phone
**Files:** `lib/phone/{screens,extended}/`, `lib/media/screen_view.dart`, `lib/desk/screens/` (PCScreens)
**Gives:** role `screen` with `{mode: extend|mirror|app, place, touch, pen, turn, sharpness, smoothness}`; `ScreenView(onPointer:)`
- [x] Touch: one finger moves and clicks at that point, two scroll, hold is right click. The arranging page
      moves monitors by dragging, and snaps their edges.
**Tests:** a touch at a phone point gives the right desktop point for every rotation, scale and letterbox; turning
changes the monitor once, not three times; leaving the page asks nothing and removes the monitor.
**Done when:** 60 pictures a second and under 60 ms on Wi-Fi 6, for each system D1 supports.

### [x] D4: Remote and game stream
**Files:** `lib/phone/{remote,stream}/`
- [x] Remote: the picture with zoom, a touchpad strip, keyboard, volume, sleep, lock and deck. Several monitors:
      swipe between them. Stream: D2 at the game's size with G1's gamepad on top and PC sound from A3, in time
      with the picture within 40 ms.
**Tests:** direct touch and pointer mode land where expected while zoomed; opening the keyboard moves the typing
place into view.

### [x] D5: Drawing
**Files:** `lib/phone/draw/`, `lib/core/pen.dart`, `rust/engine/src/pen/{mod,windows,macos,linux}.rs`
**Gives:** `PenEvent { x, y: f32, pressure: f32, tilt_x, tilt_y: i8, eraser, hover, down: bool }` over the data channel, up to 240 a
second; `trait PenSink { fn pen(&mut self, e: &PenEvent, area: Rect); }`
- [x] Windows `InjectSyntheticPointerInput`, Linux a `uinput` tablet with pressure and tilt, macOS tablet events.
      Pressure curve, area mapping (monitor, whole screen, window), keys at the side, hold to pan.
- [x] While a pen is near, fingers are ignored. Whiteboard: a page drawn on the phone, shown full screen on the
      PC, saved as PNG or PDF. Signature: ink with a clear background, pasted at the cursor.
**Tests:** the curve at 0, 0.5 and 1; a palm during a stroke does nothing; the area keeps the drawing's shape; a dropped
link lifts the pen.
**Done when:** pressure shows in Krita on all three systems and in Photoshop on Windows and Mac.

### [x] D6: Wall, frame, clock and class
**Files:** `lib/phone/wall/`, `rust/engine/src/wall/`, `web/view/`
**Gives:** `Tile { device, src: Rect, rotation }`; `find_tiles(photo) -> Vec<Tile>`
- [x] Each screen shows a marker, one photo finds all their places and angles. Every device plays its part
      against one shared clock. Without a photo, drag them in place.
- [x] Photo frame from a PC folder, clock with the next calendar event, lamp. A dark room turns it off.
- [x] Share to a class: view only in the browser, by QR with a key, up to 30, as pictures at 5 a second when more
      than 6 watch.
**Tests:** five markers in a slanted photo are found within 2% of their place; two clocks agree within 5 ms on loopback;
the 31st viewer gets a clear message.

---

## P: the phone on the computer

### [x] P1: See and control the phone
**Files:** `android/.../PhoneScreen.kt`, `lib/media/phone_screen_sender.dart`, `lib/desk/phone/` (PCPhone)
**Gives:** stream `phone`; messages `phone.tap`, `phone.swipe`, `phone.key`, `phone.text`
- [x] MediaProjection for the picture, an Accessibility service for touch. Android asks before each session.
      Screenshot and recording are saved on the PC. Dropping a file on it is not offered: that is yfme's job.
**Tests:** window point to phone point in every rotation; the phone shows the shared bar while it runs; Stop ends both.

### [x] P2: Notifications and calls
**Files:** `android/.../Notifications.kt`, `lib/desk/phone/`
**Gives:** message `note { key, app, title, text, time, can_reply }`, `note.reply`, `note.dismiss`, `call { who, state }`
- [x] Per-app choice. Reply and dismiss act on the phone. Calls show who is calling, with answer and decline.
      The call's sound can stay on the phone if its maker does not allow moving it; write in `findings.md` which do.
**Tests:** repeats of one notification update it; nothing is written to disk; a locked PC hides the text.

### [x] P3: One keyboard, many computers
**Files:** `rust/engine/src/edge/`, `lib/desk/input/`
- [x] The pointer passes the chosen edge after 200 ms of pushing. Keys and mouse then go to the other computer
      through its own link. Ctrl Alt Home, or a lost link, always brings them back at once. Computers pair with
      each other the way phones do.
**Tests:** no key stays held on either side; the pointer comes back when the other computer sleeps.

---

## W: camera jobs

### [x] W1: Watch
**Files:** `lib/phone/watch/`, `rust/engine/src/watch/`
**Gives:** `Motion::feed(&Frame) -> Option<MotionEvent>` with an area drawn by the person; `SoundWatch` for crying and barking
- [x] Clips from 5 seconds before to 10 after, saved on the PC, at most 5 GB, oldest first. Talk back, lullaby,
      light. Alerts to every paired device that is open on the same network.
**Tests:** a light switched on is not movement; movement outside the area is ignored; losing the camera for 60 seconds alerts.

### [x] W2: Scan
**Files:** `rust/engine/src/media/page.rs`, `lib/phone/scan/`
**Gives:** `find_page(&Frame) -> Option<[Point; 4]>; flatten(&Frame, [Point; 4]) -> Frame`
- [x] Document camera as the webcam, pages to PDF, text by ML Kit on the phone, codes typed at the cursor. "Keep
      scanning" adds pages.
**Tests:** corners within 1% on ten sample photos with known corners; a hand over one corner keeps the last shape; the
PDF opens with the right number of pages.

### [x] W3: Shoot
**Files:** `lib/phone/shoot/`, `rust/engine/src/media/timelapse.rs`
- [x] Time-lapse with interval and length, stop motion with a ghost of the last picture, remote shutter with a
      timer or a raised hand. Full-size photos go to the PC, which makes the video.
**Tests:** the film's length is count divided by speed; taking a picture out renumbers; a low battery ends cleanly with
what was taken.

---

## T: words and music

### [x] T1: Dictate, captions and translate
**Files:** `rust/engine/src/speech/`, `lib/phone/dictate/`, `rust/engine/src/overlay/captions.rs`
**Gives:** `Speech::feed(&[f32]) -> Vec<Heard { text, final_: bool, lang }>`
- [x] Speech models run on the computer through `whisper.cpp`, small ones first, downloaded on request. Voice commands
      "new line", "delete that", "open <app>" and "mute me". Captions for any PC sound. Translation only for language
      pairs with a free model that runs on the device, listed in `findings.md` with its licence.
**Tests:** a recorded sentence gives the expected words; "delete that" removes exactly the last sentence; nothing leaves the
computer (a test blocks the network).

### [x] T2: Pads, piano and DJ
**Files:** `rust/engine/src/midi/`, `lib/phone/pads/`
- [x] `midir` with a virtual port on macOS and Linux. Windows has no built-in one before its new MIDI service, so use that
      where present, or a free loopback port the person installs. Force from touch size where the phone has it.
      Snap to scale, record to a `.mid` file.
**Tests:** note on and off always come in pairs, also after a lost link; C minor never gives E; the file opens with the same notes.

### [x] T3: Several phones as speakers
**Files:** `rust/core/src/clock.rs`, `rust/bridge/src/speaker.rs`, `lib/media/sync_player.dart`
**Gives:** `Clock::offset(&self) -> f64`
- [x] Each phone keeps 150 ms and plays against the PC's clock. "Line up" plays a chirp from each phone in turn and measures
      it with the mic of one.
**Tests:** clocks agree within 1 ms on loopback after 10 seconds; a phone that joins late starts in time.

---

## U: easy control, automations and plugins

### [x] X1: Easy control
**Files:** `lib/phone/access/`, `rust/engine/src/access/`
- [x] Head pointer with a raised brow or hold to click, voice control from T1, switch scanning over the deck and
      keyboard, ignoring shaky taps, one-handed layouts for every control page.
**Tests:** hold to click at the chosen time; scanning reaches every button; a tremor of 12 px does not drag.

### [x] U1: Automations
**Files:** `rust/engine/src/auto/`, `lib/phone/auto/`, `lib/desk/auto/` (PCAuto)
**Gives:** `Rule { id, name, on, when: Trigger, only: Vec<Condition>, then: Vec<DeckStep> }`
- [x] Triggers: app opens or closes, device connects or leaves, near or far by Bluetooth, NFC tag, time, battery, camera or
      mic in use. Steps are the deck's steps plus roles and presets. "Start it when" in PresetEdit makes the
      same kind of rule. "Run now", and a log of the last 50 runs. A rule
      runs at most 10 times a minute and never starts itself.
**Tests:** one per trigger with made-up events; the loop guard; "until it closes" undoes its step.

### [x] U2: Plugins
**Files:** `rust/engine/src/plugins/`, `docs/plugins.md`, `examples/plugins/`
**Gives:** a folder with `plugin.json` (`id, name, version, icon, permissions[], main?`) and, if it has code, one Lua file run by `mlua`
- [x] A plugin can add deck steps, voices, layouts, sounds and triggers. Lua gets no files, programs or network except what
      `permissions` names and the person allowed. 50 ms per call and 64 MB, then it is stopped. Added from a folder or
      a zip; there is no store and no server.
- [x] Two examples: smart lights over the local network, and extra voices without code.
**Tests:** an endless loop is stopped; reading a file without permission fails; a new permission asks again; removing one
leaves nothing behind.

### [x] U3: TV remote
**Files:** `rust/engine/src/tv/`, `lib/phone/tv/`
**Gives:** `trait Tv { fn find() -> Vec<TvInfo>; fn pair(..); fn key(TvKey); fn open(url) }`
- [x] Roku, Android TV and DLNA first, then Samsung and LG through their local interfaces. Only those tested on a real
      device are listed.
**Tests:** recorded answers from each kind; a TV that is off says so.

---

## R: finish and ship

### [ ] R1: When things go wrong

**Files:** `rust/engine/tests/chaos.rs`, `integration_test/`, fixes where needed
**Needs:** every other group

- [x] A test that runs a phone `Hub` and the engine with recorders for 60 seconds while it cuts the link at
      random moments. After every cut: no key is stuck, roles come back, the camera size is the same.
- [ ] By hand on each system, results in `findings.md`: sleep and wake; change Wi-Fi; phone locked; phone
      app killed; engine killed; camera taken by another phone app; permission removed in settings; two
      phones at once; VPN on; 5 GHz to 2.4 GHz.

**Done when:** none of these needs a restart of either app.

### [ ] R2: Speed and size

**Files:** `tool/measure.dart`, `docs/findings.md`

- [ ] Measure every speed target of the spec on one real pair for each computer system.
- [ ] With nothing on, the engine uses under 1% of a processor core and the app does not draw. Webcam at
      1080p30 without effects uses under 25% of one core on a 5-year-old laptop.
- [ ] Anything over its target gets a fix, or an entry in `findings.md` with the cause.

### [x] R3: Packages and the page

**Files:** `.github/workflows/build.yml`, `windows/installer.iss`, `packaging/`, `site/index.html`, `README.md`, `CHANGELOG.md`

- [x] A tag `v1.0.0` builds everything and makes a draft release with `SHA256SUMS.txt`.
- [x] Windows installer: registers the camera library, adds the firewall rule, starts with Windows if
      chosen, and removes all of it when uninstalled. Linux: AppImage, `.deb` and `.tar.gz`. macOS: dmg.
- [x] An `altstore.json` source for sideloading tools, made from the release.
- [x] `site/index.html`: the wordmark, one sentence, the right download for the visitor's system, and "Already
      have yfph? Open it and scan from there." It loads nothing from other websites and never reads the
      part after `#`.
- [x] Smoke test in CI: each desktop build starts, `yfph-engine check` runs, and the app opens its first page.

- [x] `CHANGELOG.md` and the release text say what yfph does in plain words, how to install it on each system,
      and under "Not tried on a real device" everything in `docs/device-tests.md` that is still open.

**Done when:** the draft release `v1.0.0` exists with every file attached, `test.yml` and `build.yml` are
green on that commit, and every picture in `prototype/screens/` is a working page in the app.

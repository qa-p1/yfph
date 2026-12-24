# Group G: Games and presenting

What was built in this part, and what the next person must know.

## G1: Gamepad
- **Files:** `rust/engine/src/gamepad/{mod,windows,linux,keys}.rs`, `lib/media/pad_sender.dart`, `lib/phone/gamepad/gamepad_screen.dart`
- **Summary:** Implemented `PadState` (18-byte unordered datagram, standard Xbox bit layout, 8% radial dead zone), `PadSession` (late packet drop + 500 ms neutral release timeout), Windows ViGEmBus 1.22.0 XUSB report mapping, Linux `uinput` Xbox controller, `KeyMapPad` for macOS/keymap mode, and `GamepadScreen` (`Gamepad-dark.png`).
- **Tests:** `rust/engine/tests/games_tools.rs` (`g1_gamepad_...`) & `test/phone/games_tools_test.dart`.

## G2: Tilt, wheel and layouts
- **Files:** `lib/core/pad/{tilt,layout}.dart`, `assets/layouts/*.json`, `lib/phone/{wheel,layouts}/`
- **Summary:** Implemented `Tilt` (0 at resting hold, ±1 at target angle), `PadLayout`/`PadPart` (8 px grid snapping min 44 px, QR encode/decode with `AppFailure` on corrupt payload), 6 built-in JSON layouts verified non-overlapping from `568×320` to `1024×768`, `WheelScreen` (`Wheel-dark.png`), and `LayoutsScreen` (`Layouts-dark.png`).

## G3: Air mouse, laser and slide extras
- **Files:** `lib/core/air_mouse.dart`, `rust/engine/src/overlay/{mod,windows,macos,linux}.rs`, `rust/engine/src/apps/slides/mod.rs`
- **Summary:** Implemented `AirMouse` (0.5°/s shake floor + 300 ms still stop), click-through `Overlay` (Laser/Spotlight/Magnify/Ink clearing on role stop and link loss, Linux capability detection), and `SlideInfo` parser for PowerPoint/Keynote.

## G4: Party mode
- **Files:** `rust/engine/src/party/mod.rs`, `web/party/index.html`, `lib/phone/party/party_screen.dart`
- **Summary:** Implemented local `axum` HTTP + WebSocket Party server running only while active, 16-byte session key gate (HTTP 403 on wrong/missing key), max 8 players with reload player-number persistence, arrival-ordered buzzer lock, zero-framework HTML/JS controller hiding tilt on HTTP, clean TCP listener teardown on stop, and `PartyScreen` (`Party-dark.png`).

## G4 again: Party

`rust/engine/src/party/`, `features/party.rs`, `web/party/index.html`, `lib/phone/party/`. Every friend gets a controller of their own; quiz buzzer, drawing and wheel work in
the browser. Tested: joining with the code, the buzzer race, pads that let go when somebody leaves, the port closing with the role; the page
looked at in a real browser, upright and sideways. Not tried: a phone of a friend, a game.

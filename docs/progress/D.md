# Group D: Screens and drawing (WIP)

> **Status:** Work in progress — Rust engine modules, web viewer, and unit tests were committed in `7243d4d`; Flutter UI screens, Dart coordinate/pen controllers, and plan checkboxes remain open.

## Committed in `7243d4d` (WIP)

- **D1 (`rust/engine/src/vscreen/{mod,windows,macos,linux}.rs`, `rust/engine/examples/screen_proof.rs`):**
  `VScreens` trait (`add`, `change`, `remove`), `ScreenSpec`, `ManagedVScreens` with crash-orphan cleanup persisted via `vscreens.json`, `RecordingVScreens` test double, Linux desktop backend detection (`Hyprland`, `Sway`, `PortalVirtual` for GNOME/KDE, `MirrorOnly` fallback), Windows Virtual-Display-Driver hook, and runtime-checked macOS `CGVirtualDisplay` hook.
- **D2 (`rust/engine/src/media/screen/{mod,windows,macos,linux}.rs`, `rust/engine/src/media/screen_sender.rs`):**
  `ScreenSource::{Monitor, Window}`, `ScreenFrame`, `ScreenError::WindowClosed`, software cursor compositing (`draw_cursor`), and `ScreenSender` with `ScreenQuality` (`4–40 Mbit/s`, `15–60 fps`), unchanged-frame skipping (<50 kbit/s when still), and 300 ms full-quality still refresh.
- **D5 (`rust/engine/src/pen/{mod,windows,macos,linux}.rs`):**
  `PenEvent`, `PenSink`, `map_aspect_preserving`, `PenSession::on_link_lost` (auto pen-lift on disconnect), and OS pen backend modules (Windows `InjectSyntheticPointerInput`, Linux `uinput` tablet, macOS tablet events).
- **D6 (`rust/engine/src/wall/mod.rs`, `web/view/index.html`):**
  `Tile`, `find_tiles` marker geometry solver, `ClassShare` (up to 30 viewers, drops to 5 fps snapshots above 6 viewers, clear rejection for 31st viewer), and zero-framework view-only browser page `web/view/index.html`.
- **Tests:** `rust/engine/tests/screens_phone.rs` — 5/5 passing on Linux (`cargo test --manifest-path rust/Cargo.toml --test screens_phone`).

## Remaining to finish Group D

- Verify `cargo run --manifest-path rust/Cargo.toml --example screen_proof -- --dry-run` and add the real-OS monitor table to `docs/findings.md` (D1).
- Create Dart controllers: `lib/media/screen_view.dart` (`ScreenView(onPointer:)` with rotation/scale/letterbox coordinate transform) and `lib/core/pen.dart` (pressure curve, palm rejection, aspect area map).
- Build and wire screens in `lib/app/router.dart`: `lib/phone/{screens,extended,remote,stream,draw,wall}/` and `lib/desk/screens/pc_screens_screen.dart`.
- Add Flutter widget/transform/pen tests (`test/phone/screens_phone_test.dart`), add real-device entries to `docs/device-tests.md`, and tick D1–D6 in `docs/plan.md`.

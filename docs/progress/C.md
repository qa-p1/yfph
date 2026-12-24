# Progress: Group C (control)

What was built in this part, and what the next person must know.

## C1: Pointer and keys on three systems
- Implemented `rust/engine/src/input/{mod,keymap,windows,macos,linux}.rs` (`InputSink`, `PixelCarry`, `RecordingInput`, `SharedInput`, complete USB HID Usage Page 0x07 -> Windows VK+scan / macOS CGKeyCode / Linux evdev mapping table, Windows `SendInput` 1/120 wheel, macOS `CGEvent` drag & double/triple-click state, Linux `/dev/uinput` `evdev` with `REL_WHEEL_HI_RES`).
- Wired role-gated `in.*` injection and automatic `release_all()` on link loss, role stop, `StopAll`, `Bye`, and shutdown in `rust/engine/src/session.rs`.
- Verified in `rust/engine/tests/input.rs` (10×0.3=3, full 3-OS HID map check, closed link releases held Shift+Left button, `in.*` ignored when input role is off).

## C2: Typing
- Implemented `lib/core/type_sync.dart` (`TypeSync` grapheme-cluster diffing), `rust/engine/src/input/text.rs`, Windows `KEYEVENTF_UNICODE`, macOS `CGEventKeyboardSetUnicodeString`, and Linux ASCII-direct + clipboard-paste-and-restore Unicode typing.
- Verified `test/core/type_sync_test.dart` (emoji skin tone, Hindi, Arabic, Japanese, autocorrect) and `rust/engine/tests/input.rs` (`c2_forty_characters_in_one_second_arrive_in_order_including_unicode`).

## C3: Touchpad gestures
- Implemented `lib/core/gestures.dart`, `assets/gestures.json`, verified in `test/core/gestures_test.dart` (commit `02abc7d`).

## C4: App in front, shortcuts and setup
- Implemented `rust/engine/src/apps/{mod,front,shortcuts}.rs` (Hyprland/Sway/X11/macOS/Windows front-app detection, clean `None` on GNOME Wayland, 500ms polling in `Session`), `assets/shortcuts.json` (16 apps × 3 OSes with official `doc_url`s), and `rust/engine/src/setup/{mod,input,vcam,vmic}.rs` (`Setup` trait wired into `Session` commands and `yfph-engine check`).
- Verified `c4_shortcuts_json_matches_schema_and_every_key_exists_in_keymap` and `c4_refused_setup_reports_needed_and_undo_leaves_no_files_in_fake_root`.

## C5: Deck, presets and slides
- Implemented `rust/engine/src/deck/{mod,run,obs,window}.rs` (`DeckRunner` with all 14 step kinds, press-again cancellation, authoritative `rev` check, `scriptAllowed` phone-rejection & path-change reset, OBS WebSocket v5 client & two-state button sync, cross-platform window placement, front-app `dispatch_slide_action`).
- Implemented `lib/core/presets.dart` (`PresetRunner`), `assets/{deck,presets}.json`, verified in `test/core/presets_test.dart` and `rust/engine/tests/input.rs`.
- Added hardware verification steps for C1 & C2 to `docs/device-tests.md`.

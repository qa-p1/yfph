# Progress: Group F (Foundation)

What was built in this part, and what the next person must know.

## F1: Project, checks and builds
- **Commit:** `67c9681` (`chore: bootstrap Flutter project, Rust workspace, icons, checks and CI`)
- **Tests:** 5 Flutter tests (`check_imports_test.dart`, `widget_test.dart`), 1 Rust test (`version.rs`), `yf_kit: OK`, 0 analyze/clippy issues.
- **Notes:** Upgraded local Flutter to 3.50.4 / Dart 3.14.4; installed `flutter_rust_bridge_codegen` 2.13.0 at `/home/antigravity/.local/bin/flutter_rust_bridge_codegen`.

## F2: Models, commands and messages
- **Status:** Done
- **Files:** `lib/core/{failure,models,commands,core_api,store}.dart`, `rust/core/src/{model,message}.rs`, `test/fixtures/{msg_*,cmd_*}.json` (55 shared fixtures), `test/core/{models,commands,store}_test.dart`, `rust/core/tests/fixtures.rs`.
- **Tests:** All 32 wire message fixtures and 23 command fixtures round-trip identically in both Dart and Rust; unknown tags decode to `Unknown` and extra fields are ignored; atomic `JsonStore` + `.broken` quarantine verified.

## F3: App frame and FakeCore
- **Status:** Done
- **Files:** `lib/core/fake_core.dart`, `lib/ui/parts.dart`, `lib/app/{boot,router,app}.dart`, `lib/main.dart`, `test/support/{pump,shots}.dart`, `test/app/{router,fake_core}_test.dart`.
- **Tests:** 17/17 Flutter tests passing; initial routes verified for empty vs paired states; all phone and desktop routes render cleanly across 320×568, 390×844, 1024×768, and 1280×800; `StopAll` turns every role off.

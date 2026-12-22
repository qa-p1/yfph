# Progress: Group F (Foundation)

## F1: Project, checks and builds
- **Status:** Done (CI workflows triggered on push)
- **Checks run:**
  - `dart format --set-exit-if-changed lib test tool` — OK
  - `dart run tool/check_imports.dart` — OK
  - `flutter analyze` — No issues found
  - `flutter test` — 5/5 passed (`test/tool/check_imports_test.dart`, `test/widget_test.dart`)
  - `dart run packages/yf_kit/tool/kit.dart check` — `yf_kit: OK`
  - `cargo fmt --manifest-path rust/Cargo.toml --all --check` — OK
  - `cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings` — OK (0 warnings)
  - `cargo test --manifest-path rust/Cargo.toml` — passed (`version_flag_prints_engine_version`)
- **Notes for next tasks:**
  - Upgraded local Flutter to 3.50.4 / Dart 3.14.4 (`packages/yf_kit` requires Flutter >= 3.50.2).
  - `flutter_rust_bridge_codegen` 2.13.0 is installed at `/home/antigravity/.local/bin/flutter_rust_bridge_codegen`.
  - Remember `flutter_rust_bridge_codegen integrate` touched `packages/yf_kit` during `dart format` — always keep `packages/yf_kit` pristine (`kit.dart check`).
  - `rust_builder/pubspec.yaml` is restricted to `android` and `ios` only; desktop uses `yfph-engine` via `tool/engine.dart`.

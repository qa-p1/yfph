# Findings

What real machines and libraries did, with the date, system version and steps. Facts here win over
the spec's platform tables.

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

## To prove first

- Virtual camera on Windows 11, Linux and macOS (task M1).
- Virtual mic on Windows, Linux and macOS (task M2).

# Group K: Cable, Bluetooth and tools

## K1: Cable
- **Files:** `rust/engine/src/usb/{mod,android,apple}.rs`
- **Summary:** Implemented USB tethering/interface classification (`"USB"` preference over `"Wi-Fi"`), Android ADB reverse tunnel command planner (`adb_reverse_args`, `parse_adb_devices`), Apple `usbmuxd` endpoint helper, and <3 s failover to Wi-Fi on cable unplug.

## K2: No-install Bluetooth mode
- **Files:** `android/app/src/main/kotlin/io/github/qap1/yfph/HidBridge.kt`, `lib/core/bluetooth_keyboard.dart`, `lib/phone/bluetooth/bluetooth_screen.dart`
- **Summary:** Implemented Android 9+ `BluetoothHidDevice` Kotlin bridge with composite keyboard/mouse/consumer HID descriptor, exact Dart HID report encoders (`"A"`, `Shift+Tab`, mouse `(-5,3)`, `MediaKey.up`, non-US character reporter), and `BluetoothScreen` (`Bluetooth-light.png`, `Bluetooth-dark.png`).

## K3: Jog, Stats and power
- **Files:** `rust/engine/src/stats/mod.rs`, `rust/engine/src/apps/power.rs`, `lib/core/jog_wheel.dart`, `lib/phone/{jog,stats}/`
- **Summary:** Implemented `sysinfo 0.40` PC telemetry sampler (CPU/GPU-opt/memory/temp-opt/net/disk/top processes), `PowerScheduler` (10 s cancellable Restart/Shut down), 102-byte WoL magic packet, 20 s Bluetooth RSSI `WalkAwayGuard`, Linux-only `loginctl unlock-session`, 15° accelerating `JogWheelMath`, `JogScreen` (`Jog-dark.png`), and `StatsScreen` (`Stats-dark.png`, hides missing GPU/temp tiles).

## K4: Command line
- **Files:** `rust/engine/src/cli.rs`, `rust/engine/src/main.rs`
- **Summary:** Implemented `yfph-engine start|stop|preset|mute|deck|status [--json]|check` with exact exit codes (`0` ok, `1` failed/ambiguous, `2` usage, `3` not running) and case-insensitive name matching listing all ambiguous candidates.

# Group K: Cable, Bluetooth and tools

What was built in this part, and what the next person must know.

## K1: Cable
- **Files:** `rust/engine/src/usb.rs`, `rust/core/src/{offer,hub}.rs`, `lib/core/cable.dart`
- **Summary:** The first version planned commands and chose between made-up addresses, and nothing used it. Now the addresses of a cable go
  first, `adb` opens doors for a phone with USB debugging, and both sides say "USB". `tests/cable.rs` pulls the cable while the
  camera runs.

## K2: No-install Bluetooth mode
- **Files:** `android/app/src/main/kotlin/io/github/qap1/yfph/HidBridge.kt`, `lib/core/bluetooth_keyboard.dart`, `lib/phone/bluetooth/bluetooth_screen.dart`
- **Summary:** Implemented Android 9+ `BluetoothHidDevice` Kotlin bridge with composite keyboard/mouse/consumer HID descriptor, exact Dart HID report encoders (`"A"`, `Shift+Tab`, mouse `(-5,3)`, `MediaKey.up`, non-US character reporter), and `BluetoothScreen` (`Bluetooth-light.png`, `Bluetooth-dark.png`).

## K3: Jog, Stats and power
- **Files:** `rust/engine/src/stats/mod.rs`, `rust/engine/src/apps/power.rs`, `lib/core/jog_wheel.dart`, `lib/phone/{jog,stats}/`
- **Summary:** Implemented `sysinfo 0.40` PC telemetry sampler (CPU/GPU-opt/memory/temp-opt/net/disk/top processes), `PowerScheduler` (10 s cancellable Restart/Shut down), 102-byte WoL magic packet, 20 s Bluetooth RSSI `WalkAwayGuard`, Linux-only `loginctl unlock-session`, 15° accelerating `JogWheelMath`, `JogScreen` (`Jog-dark.png`), and `StatsScreen` (`Stats-dark.png`, hides missing GPU/temp tiles).

## K4: Command line
- **Files:** `rust/engine/src/cli.rs`, `rust/engine/src/main.rs`, `windows/yfph.cmd`, `packaging/linux/`
- **Summary:** The first version said "ok" without waiting for an answer, also without a phone. Now it says what the engine and the phone
  said, chooses a phone that is connected, and `mute` does the same as the hotkey. `yfph` alone opens the app.

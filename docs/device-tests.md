# Checks that need a real device

Everything that was built but could not be tried without hardware. One entry each: the task, the devices
needed, the exact steps, what should happen, and where to look in the code if it does not. Remove an entry
when it was tried and works.

## L3: Reconnect after Wi-Fi toggle
- **Devices needed:** One computer (Windows, macOS, or Linux) + one Android phone and one iPhone on the same Wi-Fi network.
- **Steps:** Pair phone and computer. Confirm the phone shows connected on Home. Turn Wi-Fi off on the phone for 10 seconds, then turn Wi-Fi back on.
- **Expected:** The link drops to `Reconnecting`, active roles pause, and the phone reconnects automatically within 3 seconds of Wi-Fi coming back and restores paused roles.
- **Where to look if it fails:** `rust/core/src/reconnect.rs`, `rust/engine/src/discovery.rs`, `lib/core/discovery.dart`, `lib/core/real_core.dart`.

## L4: First pairing between phone and computer
- **Devices needed:** One computer running yfph desktop + one Android phone and one iPhone running yfph.
- **Steps:** Open yfph on the computer (opens `/desk/pair` with QR and 6-digit code). Open yfph on the phone, tap `Connect a computer`, scan the QR code (and separately test typing the 6-digit code).
- **Expected:** Both devices trust each other, appear on each other's Home / Devices pages, and survive restarting both apps without re-pairing.
- **Where to look if it fails:** `rust/core/src/handshake.rs`, `rust/engine/src/ipc.rs`, `rust/bridge/src/session.rs`, `lib/core/engine_core.dart`, `lib/core/real_core.dart`.

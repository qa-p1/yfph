# Group P: The phone on the computer (WIP)

> **Status:** Work in progress — Android native bridges and Rust edge-handoff engine were committed in `7243d4d`; Flutter UI screens, AndroidManifest service registrations, and plan checkboxes remain open.

## Committed in `7243d4d` (WIP)

- **P1 (`android/app/src/main/kotlin/io/github/qap1/yfph/PhoneScreen.kt`):**
  Android `AccessibilityService` touch/swipe/key gesture injection helper for remote phone control (no file drag-and-drop, per the "Not ours" rule in `AGENTS.md`).
- **P2 (`android/app/src/main/kotlin/io/github/qap1/yfph/Notifications.kt`):**
  Android `NotificationListenerService` bridge forwarding live notifications (`key`, `app`, `title`, `text`, `time`, `can_reply`) and reply/dismiss actions in memory only without persisting notification text to disk.
- **P3 (`rust/engine/src/edge/mod.rs`):**
  `EdgeHandoff` state machine with 200 ms edge-push threshold, immediate return on `Ctrl+Alt+Home` (HID `0x4A`), link loss, or peer sleep, releasing held keys on both sides.
- **Tests:** Covered in `rust/engine/tests/screens_phone.rs` (5/5 passing on Linux).

## Remaining to finish Group P

- Register `PhoneScreen` (`AccessibilityService`) and `Notifications` (`NotificationListenerService`) in `android/app/src/main/AndroidManifest.xml`.
- Create `lib/media/phone_screen_sender.dart` (MediaProjection capture + shared-status indicator).
- Build and wire `lib/desk/phone/pc_phone_screen.dart` (`/desk/phone`, hiding notification text when PC is locked, without file drag-and-drop or chat).
- Wire edge-handoff controls into `lib/desk/input/pc_input_screen.dart`.
- Add tests, real-device entries in `docs/device-tests.md`, call-audio notes in `docs/findings.md`, and tick P1–P3 in `docs/plan.md`.

# Group W: Camera jobs

What was built in this part, and what the next person must know.

- **W1 Watch:** `rust/engine/src/{watch,features/watch*}`, `lib/phone/watch/`, `lib/media/watch_sender.dart`. Movement in an area, sounds by
  YAMNet, clips from before the alert, at most 5 GB.
- **W2 Scan:** `rust/engine/src/media/page*`, `lib/phone/scan/`. Finding and flattening a page, PDF, text on the phone, codes.
- **W3 Shoot:** `lib/phone/shoot/`. Time-lapse, stop motion and the shutter from the computer.

All with tests on pictures and sounds made here. A real room, page and tripod are in `docs/device-tests.md`.

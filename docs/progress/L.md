# Progress: Group L (link, engine IPC, and phone bridge)

What was built in this part, and what the next person must know.

## L1: Keys, trust and offers
- Implemented `rust/core/src/{identity,trust,offer,error}.rs`: Curve25519 identity (`0600` on Unix, redacted `Debug`), atomic `TrustStore` (`trust.json`, corrupt -> `.broken`), uniform 6-digit `OsRng` offers with QR link `< 500` chars (`https://qa-p1.github.io/yfph/#p=...`) and prioritized `local_addrs()` (max 6).
- Tests: 11 unit tests passing (`identity`, `trust`, `offer`).

## L2: Frames, handshakes and Hub
- Implemented `rust/core/src/{wire,handshake,link,hub}.rs` and `rust/core/tests/link.rs`: Noise_XXpsk3 / Noise_XX + SPAKE2 + BLAKE3, 4-byte BE framing with 65,535-byte chunks and 4 MiB cap, 512-message queue overflow -> `link_lost`, 10s handshake timeout, max 8 unfinished handshakes, 3 wrong codes -> new offer.
- Tests: 11 real loopback TCP integration tests passing.

## L3: Finding each other and coming back
- Implemented `rust/core/src/reconnect.rs` (backoff 0, 0.5, 1, 2, 4, 5, 5... s, `kick()`, 150 ms staggered `race_connect`), `rust/engine/src/discovery.rs` (`mdns-sd` `_yfph._tcp.local.` announcer + interface refresh), and `lib/core/discovery.dart` (`bonsoir` 7 `_yfph._tcp` browser + TXT parser).
- Hardware Wi-Fi toggle check on Android & iPhone recorded in `docs/device-tests.md`.

## L4: Engine, its window and the phone bridge
- Implemented `rust/engine/src/{main,ipc,session}.rs` (`127.0.0.1:0` loopback IPC, `0600` `engine.json`, token auth, Kind 0 JSON / Kind 1 RGBA preview framing, `yfph-engine check`, orphan timer), `rust/bridge/src/{api,session}.rs` (`start`, `send`, `stop`), `lib/core/{decoder,real_core,engine_core}.dart`, and updated `lib/app/boot.dart`.
- Tests: 6 Rust IPC/Session/CLI tests + 1 Rust bridge test + 8 Dart `test/core/link_core_test.dart` tests passing (including live Dart `EngineCore` <-> Rust `yfph-engine` sub-200ms state updates, 3 automatic crash restarts, and `engine_down` on the 4th crash).

## L5: Roles
- Implemented `rust/core/src/roles.rs`, `rust/engine/src/session.rs` role orchestration (`UseDevice` sends `Bye(Switched)`), and `lib/core/role_driver.dart` (`RoleDriver`, `RoleDriverHost`, `RealCore.addDriver`).
- Verified start from either side, stop during starting ends `off`, `StopAll`, link loss pauses & reconnect restores, throwing driver sets `failed` with its code, iOS background failure message (`"Open yfph on your iPhone"`).

# Group R: Finish and ship

What was built in this part, and what the next person must know.

- **R1:** `tests/media.rs` breaks the link at random for `YFPH_CHAOS` seconds (60 in CI, 12 otherwise). By hand: `docs/device-tests.md`, R1.
- **R2:** `tool/measure.dart` and `cargo run --example speed`; the numbers are in `docs/findings.md`. The delays need a real pair: R2 there.
- **R3:** `.github/workflows/build.yml` builds everything, starts each package with `tool/smoke.py`, installs and removes the Windows one, and
  with `release` set to `v1.0.0` makes the draft. The names of the files are compared by `test/tool/release_test.dart`.
- **Found by the cloud machines:** the engine did not end while a script kept asking it; a connection took a second longer because the first
  packet of the encryption was dropped (`media/peer.rs`, `hello`); an alert of Watch was lost when the other phone was away for a moment
  (`features/guard.rs`, `deliver`); ML Kit's reports to Google (see `docs/findings.md`); picture and sound that trickled, on a Mac up to a
  standstill, because each packet waited for a timer (`media/peer.rs`, `due`). Each has a test or a check in the build.
- **One test on a Mac:** run the workflow `test` with `one` set to its name. When no Mac with Apple's chip is free, set `mac` to `macos-15-intel`.
- **To publish:** put the Android key into the secrets `YFPH_KEYSTORE_B64`, `YFPH_KEYSTORE_PASSWORD`, `YFPH_KEY_ALIAS` and `YFPH_KEY_PASSWORD` and
  build again, because every later version must be signed with the same key. Turn on GitHub Pages for `site/`.

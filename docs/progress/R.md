# Group R: Finish and ship

- **R1:** `tests/media.rs` breaks the link at random for `YFPH_CHAOS` seconds (60 in CI, 12 otherwise). By hand: `docs/device-tests.md`, R1.
- **R2:** `tool/measure.dart` and `cargo run --example speed`; the numbers are in `docs/findings.md`. The delays need a real pair: R2 there.
- **R3:** `.github/workflows/build.yml` builds everything, starts each package with `tool/smoke.py`, installs and removes the Windows one, and
  with `release` set to `v1.0.0` makes the draft. The names of the files are compared by `test/tool/release_test.dart`.
- **To publish:** put the Android key into the secrets `YFPH_KEYSTORE_B64`, `YFPH_KEYSTORE_PASSWORD`, `YFPH_KEY_ALIAS` and `YFPH_KEY_PASSWORD` and
  build again, because every later version must be signed with the same key. Turn on GitHub Pages for `site/`.

# Working on yfph

yfph turns phones and tablets into any hardware a computer is missing. This file is the rules.
`docs/spec.md` says what it does, `docs/architecture.md` how it is built, `docs/design.md` how it
looks, and `docs/plan.md` the tasks in order.

## Rules that never bend

1. **Free for everyone.** No paid service, no server of ours, no paid developer account, no trial
   software. Every library must allow free use in an MIT app. GPL code may not be copied or linked.
2. **Private.** No account, analytics, ads or crash upload. The app talks to paired devices and to
   nothing else. The one exception is a download the person starts, such as a speech model.
3. **Never silent.** While a camera, mic or screen is shared, both devices show it, and one tap
   stops it.
4. **No dead buttons.** Every control works. A feature this device cannot do says why in one short
   sentence, or is hidden.
5. **Never pretend.** If the virtual camera or mic is not working, the app says so and how to fix it.
6. **One release.** Everything in the spec ships together, in one draft release. No 1.1, no "coming soon",
   no TODO, no reduced version of a feature. If one way does not work, use another that does.
7. **Not ours:** files, clipboard sync, notes and chat are not part of yfph.

## How to work

- Do tasks in plan order. Use the file paths and names the plan gives.
- Test first: write the test in the task, see it fail, make it pass.
- One commit per task, in Conventional Commits form (`feat: pair with a QR code`).
- Tick the task in the plan and add to your file in `docs/progress/`: the task, the commit, the test output,
  and anything the next person must know.
- If the plan is wrong about a fact (a library changed, a system refuses something), write what you
  saw in `docs/findings.md`, choose the closest working way inside the rules above, and go on.
- Do not add a dependency that is not in `docs/architecture.md` without a line in
  `docs/findings.md` saying why and naming its licence.

## Code

- Dart: `flutter_lints`, `dart format` at width 100. State is Riverpod 3 without code generation.
  Widgets read state and send commands; logic lives in Rust or in plain Dart classes with tests.
- Rust: `cargo fmt`, `cargo clippy -- -D warnings`. No `unwrap` or `expect` outside tests. Every
  `unsafe` block has a one-line `SAFETY:` comment.
- Errors reach the screen as an `AppFailure` with a code, a plain sentence and, where there is one,
  a fix button. Never show an exception's text.
- Log through `lib/core/log.dart` and the `log` crate. Never log keys, codes, typed text or links.
- Colours, text styles, sizes, icons and components come from `packages/yf_kit`. No colour
  literals, font sizes or corner sizes in the app. Never edit `packages/yf_kit`; its check fails if
  you do.
- Words on screen: short, plain, sentence case. A button says what it does.

## Before every commit

```sh
dart format --set-exit-if-changed lib test tool
flutter analyze
flutter test
dart run packages/yf_kit/tool/kit.dart check
cargo fmt --manifest-path rust/Cargo.toml --all --check
cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml
```

## What "done" means

A task is done when all of these are true:

- its tests exist and pass, and all checks above pass;
- everything in its "Done when" list was seen to work, on a real device or a CI machine of that system;
- a screen looks like its picture in `prototype/screens/` in light and dark (or only dark, where
  `docs/design.md` says so), works at 320 px wide
  and at 1.6 times text size, and every control has a label for screen readers;
- loading, empty and error states exist, not only the happy one;
- nothing half-finished is visible in the app.

If a step needs a device you do not have, build it completely, test everything that can be tested without
the device, and add an exact step-by-step check to `docs/device-tests.md`. Then tick the box and go on.
Never write that something was tried when it was not.

## Handy

- `YFPH_FAKE=1 flutter run` runs the app on `FakeCore`, with no second device.
- `YFPH_ENGINE=/path/to/yfph-engine` uses that engine instead of the bundled one.
- `YFPH_DIR=/some/folder` keeps all app data there, so two copies can run on one computer.

## Docs

Every README and document in yfdm, yfmp, yfme and yfph follows this.

- **No tables.** Not in Markdown, not in HTML, and none faked with aligned text or code blocks. Use a short list with a bold lead word, a sentence, or small sections with headings.
- **README order:** app icon 96 px wide with alt text; `# name`; one bold sentence and one or two plain ones; one line saying it is free and where it runs; screenshots that exist and are current; What it does; Get it; How it works; Privacy; sections only this app needs; Build it; Where things are; The yf series; Licence.
- **Documents:** one `#` title, then a line saying what the document is for. Sentence case headings. Short paragraphs. Relative links that work. The same names for the same things in all four apps.
- **Words:** plain and calm. No hype, no emojis, no em dashes. App names are lowercase (yfdm, yfmp, yfme, yfph), except in identifiers, file names and other literal values.
- **Changelog:** newest version first, `## <version>` headings, bullets.

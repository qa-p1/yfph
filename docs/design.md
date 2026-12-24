# yfph: how it looks

The look is finished. It is the prototype in `prototype/`, and its parts are ready in
`packages/yf_kit`. Building a screen means putting kit parts together until it matches its picture.

- `prototype/screens/<Name>.png`: every screen, light.
- `prototype/source/<Name>.dc.html`: the same screens as code. Read them for exact sizes, spacing and
  words. They need the viewer they were made in, so open the pictures to look at them.
- `packages/yf_kit/README.md`: every component and when to use it.
- `cd packages/yf_kit && flutter test` writes pictures of all components in light and dark to
  `build/gallery/`.

## The idea

**Calm pages, one loud thing.** Big narrow headlines, quiet cards, one strong button. Whatever is
live moves like water: the **tide**, a slow wave that fills a card or button. Nothing else moves by
itself.

## Setup

```dart
MaterialApp.router(
  theme: yfTheme(YfBrand.yfph.light),
  darkTheme: yfTheme(YfBrand.yfph.dark),
);
```

## Colour

Always `context.yf.<name>`, never a literal.

### Surfaces and lines

- `bg`: light `#E6E9F4`, dark `#090D1A`. Page.
- `surface`: light `#FFFFFF`, dark `#131930`. Card.
- `raised`: light `#F1F3FB`, dark `#1D2542`. A field or tile inside a card.
- `line`: light `#CDD4E8`, dark `#2B355A`. Lines, tracks.

### Text

- `ink`: light `#0E1530`, dark `#E8ECFA`. Text.
- `inkSoft`: light `#465078`, dark `#A9B3D4`. Second line of text.
- `inkFaint`: light `#7F89AB`, dark `#66719A`. Decoration only, never text.

### Accent and warning

- `accent`: light `#2C4BE8`, dark `#8FA3FF`. The one loud button, what is on.
- `onAccent`: light `#FFFFFF`, dark `#0A1030`. On top of accent.
- `accentSoft`: light `#D8E0FF`, dark `#232F68`. Soft fill, badges.
- `accentText`: light `#1E36B8`, dark `#B9C5FF`. Accent-coloured text.
- `warn` / `warnSoft`: light `#B92E1A` / `#FBE0DB`, dark `#FF8A78` / `#43211F`. Live, stop, delete, errors.

Presets, deck buttons and sound pads use `YfSwatch`: `cobalt`, `night`, `sun`, `brick`, `pine`,
`plum`, `apricot`, `mist`, each with `.color` and `.on` for what sits on it. Built-in presets:
Meeting `cobalt`, Gaming `night`, Streaming `brick`, Presenting `sun`, Drawing, Couch and Class `mist`.

**Always dark:** pages a person controls something with, so a bright phone never distracts. Wrap them in
`Theme(data: yfTheme(YfBrand.yfph.dark))`: Pair, Meeting, Camera, CameraLook, Multicam, Prompter, Scan,
Avatar, Watch, Shoot, Mic, Voice, Soundboard, Dictate, Touchpad, Keyboard, Jog, Draw, Gamepad, Wheel,
Stream, Layouts, Party, Pads, Extended, Remote, Deck, DeckEdit, Stats, TV, Slides. All other pages follow
the light or dark setting.

## Type

One font, Bricolage Grotesque, in the kit. Always a `YfType` style: `display` (44) for a page's one
sentence, `headline` (28), `heading` (22), `title` (19), `body` and `strong` (15), `caption` (13),
`small` (12), `number` (17), `numberSmall` (13), `big` (64) for a clock. Another weight:
`YfType.body.weight(600)`. `copyWith(fontWeight:)` has no effect on this font.

## Space and size

Gaps from `YfSpace`: `xs` 4, `s` 8, `m` 12, `l` 16, `xl` 20, `xxl` 28, `cards` 10, `blocks` 14.
Corners from `YfRadii`: pill 10, chip and badge 14, quiet button 16, main button 18, card 22, picture
26, sheet 28. Nothing tappable under 44. A phone page is at most 560 wide and centred. From 860 wide
the app shows the sidebar.

## Page patterns

- **Normal page** (most): `YfPage(title:, actions:, bottom:, children:)`.
- **Page over a picture** (Camera, Meeting, Prompter, Remote, Stream): full-screen `Stack`, `YfPill(onPicture: true)`, `YfIconButton(filled: true)`.
- **Sideways, full screen** (Gamepad, Wheel, Extended): no bars; leave with a small pill at the top.
- **Computer page** (all PC screens): `YfShell(items:, footer:)` with the page inside.
- **Sheet** (small settings): `showYfSheet`.

Computer pages use the same cards in 2 or 3 columns. Below 860 wide they become the phone layout.

## Parts yfph adds

These are built from kit parts and live in `lib/ui/`: `MuteButton` (the big round button on Mic and
Meeting: `accent` with tide while live, `raised` with `ink` while muted), `RoleCard`, `PresetTile`,
`DeckGrid`, `KeyRow`, `DeviceCard`, `QrCard`. (`CameraView`
is in `lib/media`.) If two screens need the same thing, it
goes there.

## Motion

`YfMotion`: press 110 ms, quick 160, standard 240, tide 450. Things a person starts may move. When
`context.yfCalm` is true, the tide stands still and pages switch without sliding.

Haptics: light tick on a touch key, a firmer one on mute and unmute, two on a problem. All off with
the Haptics setting.

## Words

- Sentence case, plain verbs, no exclamation marks, no "please" or "sorry".
- Say what is happening and what to do: "Desk PC is asleep. Wake it, or pick another computer."
- The logo is `yfph`, always lowercase, drawn with `YfWordmark('yfph')`; its dot pulses (`live: true`)
  while something is on.

## Accessibility

Every icon button has a label. State is never told by colour alone. Text contrast is at least 4.5 to
1, which the kit's colours already give when used as named above. Everything on the computer works
with the keyboard, with a visible focus ring. Test at 1.6 text size.

## Icon

`assets/icon/icon.svg` and `icon.png`: a phone with things plugged in around it, on a black tile.
Android gets it as an adaptive icon (tile `#0F0F11` as background, bars as foreground and as the
one-colour themed icon). The tray uses only the bars: one colour on macOS, accent on the others, and
`warn` while the mic or camera is live.

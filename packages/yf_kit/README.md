# yf_kit

The look every yf app shares: colours, type, icons and components. Apps differ in colour and in
nothing else. It has no logic, no state management and no dependencies beyond Flutter.

yfdm's copy is the original. Every other app holds an identical copy in `packages/yf_kit`.

## Use it

```yaml
dependencies:
  yf_kit:
    path: packages/yf_kit
```

```dart
import 'package:yf_kit/yf_kit.dart';

MaterialApp(
  theme: yfTheme(YfBrand.yfph.light),
  darkTheme: yfTheme(YfBrand.yfph.dark),
  home: const Home(),
);
```

Colours come from `context.yf`, text styles from `YfType`, gaps from `YfSpace`, corners from
`YfRadii`, icons from `Ph` (regular), `PhBold` and `PhFill`. Every Phosphor icon is there: the name
on phosphoricons.com in camelCase, so `video-camera` is `Ph.videoCamera`.

## Components

Each line gives what you need, then the component to use.

### Buttons

- **The main action:** `YfPrimaryButton` (one per screen).
- **Any other action:** `YfQuietButton`; `onPage: true` outside a card, `danger: true` for stop and delete.
- **An action with only an icon:** `YfIconButton`.
- **A custom tappable thing:** `YfPress`.
- **A coloured preset, pad or deck button:** `YfTile` with a `YfSwatch`.

### Cards, rows and input

- **A block of content:** `YfCard`, `YfCard.rows`; `progress:` fills it with the tide.
- **A line in a card:** `YfRow`, `YfSwitchRow`, `YfSliderRow`.
- **A heading between cards:** `YfSection`.
- **2 to 4 modes:** `YfSegmented`.
- **3 or more options:** `YfChips`.

### Status and feedback

- **A small fact:** `YfPill`; `onPicture: true` over video.
- **Camera, mic or screen in use:** `YfLive`.
- **Sound level:** `YfMeter`.
- **Progress:** `YfTide`.
- **Nothing here yet:** `YfEmpty`.
- **Sheet, toast:** `showYfSheet`, `showYfToast`.

### Pages and brand

- **A page:** `YfPage`.
- **Desktop sidebar:** `YfShell`.
- **The logo:** `YfWordmark`.

`test/gallery.dart` shows them together. `flutter test` writes pictures of it to `build/gallery`.

## Rules

- One loud button per screen.
- No colour literals, font sizes or corner sizes in an app. If the kit lacks something, add it here.
- `inkFaint` is for decoration, never for text.
- Nothing tappable is smaller than 44 by 44.
- Text is sentence case, short and plain. A button says what it does.
- To change a weight, use `style.weight(700)`. `copyWith(fontWeight:)` has no effect on this font.

## Changing the kit

Change it in yfdm, then:

```sh
flutter test && flutter analyze
dart run tool/kit.dart stamp
dart run tool/kit.dart copy ../../../yfmp
```

Each app's CI runs `dart run packages/yf_kit/tool/kit.dart check`.

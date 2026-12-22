import 'package:material_ui/material_ui.dart';

import 'palette.dart';

/// One app of the family: its lowercase name and its two palettes. Apps
/// differ in colour and in nothing else.
@immutable
class YfBrand {
  const YfBrand({required this.name, required this.light, required this.dark});

  final String name;
  final YfPalette light;
  final YfPalette dark;

  YfPalette of(Brightness b) => b == Brightness.dark ? dark : light;

  /// Your fav download manager: lagoon.
  static const yfdm = YfBrand(
    name: 'yfdm',
    light: YfPalette(
      brightness: Brightness.light,
      bg: Color(0xFFE9EDEF),
      surface: Color(0xFFFFFFFF),
      raised: Color(0xFFF4F6F7),
      ink: Color(0xFF0E1C23),
      inkSoft: Color(0xFF51626B),
      inkFaint: Color(0xFF8C9AA1),
      line: Color(0xFFD3DBDF),
      accent: Color(0xFF0C8276),
      onAccent: Color(0xFFFFFFFF),
      accentSoft: Color(0xFFCDEFEA),
      accentText: Color(0xFF07665C),
      warn: Color(0xFFB23624),
      warnSoft: Color(0xFFFBE3DF),
    ),
    dark: YfPalette(
      brightness: Brightness.dark,
      bg: Color(0xFF08131A),
      surface: Color(0xFF0F1E27),
      raised: Color(0xFF152833),
      ink: Color(0xFFE3EEF1),
      inkSoft: Color(0xFF93A7AF),
      inkFaint: Color(0xFF5D727B),
      line: Color(0xFF1D3441),
      accent: Color(0xFF34D6C4),
      onAccent: Color(0xFF032420),
      accentSoft: Color(0xFF113C3A),
      accentText: Color(0xFF6FE6D8),
      warn: Color(0xFFFF7A66),
      warnSoft: Color(0xFF3D201F),
    ),
  );

  /// Your fav music player: marigold.
  static const yfmp = YfBrand(
    name: 'yfmp',
    light: YfPalette(
      brightness: Brightness.light,
      bg: Color(0xFFF3EFE7),
      surface: Color(0xFFFFFFFF),
      raised: Color(0xFFF8F5EF),
      ink: Color(0xFF17140F),
      inkSoft: Color(0xFF57534C),
      inkFaint: Color(0xFF928C82),
      line: Color(0xFFE1DACC),
      accent: Color(0xFFF5A524),
      onAccent: Color(0xFF1A1204),
      accentSoft: Color(0xFFFCE7C2),
      accentText: Color(0xFF7A4800),
      warn: Color(0xFFB42D24),
      warnSoft: Color(0xFFFBE2DF),
    ),
    dark: YfPalette(
      brightness: Brightness.dark,
      bg: Color(0xFF0F0D15),
      surface: Color(0xFF18151F),
      raised: Color(0xFF221E2A),
      ink: Color(0xFFF7F3F9),
      inkSoft: Color(0xFFA4A0A7),
      inkFaint: Color(0xFF6F6A77),
      line: Color(0xFF322D3C),
      accent: Color(0xFFF5A524),
      onAccent: Color(0xFF1A1204),
      accentSoft: Color(0xFF3B2B12),
      accentText: Color(0xFFFFC465),
      warn: Color(0xFFFF7B70),
      warnSoft: Color(0xFF3F1D20),
    ),
  );

  /// Your fav peripheral hub: cobalt.
  static const yfph = YfBrand(
    name: 'yfph',
    light: YfPalette(
      brightness: Brightness.light,
      bg: Color(0xFFE6E9F4),
      surface: Color(0xFFFFFFFF),
      raised: Color(0xFFF1F3FB),
      ink: Color(0xFF0E1530),
      inkSoft: Color(0xFF465078),
      inkFaint: Color(0xFF7F89AB),
      line: Color(0xFFCDD4E8),
      accent: Color(0xFF2C4BE8),
      onAccent: Color(0xFFFFFFFF),
      accentSoft: Color(0xFFD8E0FF),
      accentText: Color(0xFF1E36B8),
      warn: Color(0xFFB92E1A),
      warnSoft: Color(0xFFFBE0DB),
    ),
    dark: YfPalette(
      brightness: Brightness.dark,
      bg: Color(0xFF090D1A),
      surface: Color(0xFF131930),
      raised: Color(0xFF1D2542),
      ink: Color(0xFFE8ECFA),
      inkSoft: Color(0xFFA9B3D4),
      inkFaint: Color(0xFF66719A),
      line: Color(0xFF2B355A),
      accent: Color(0xFF8FA3FF),
      onAccent: Color(0xFF0A1030),
      accentSoft: Color(0xFF232F68),
      accentText: Color(0xFFB9C5FF),
      warn: Color(0xFFFF8A78),
      warnSoft: Color(0xFF43211F),
    ),
  );

  /// Your fav me: orchid.
  static const yfme = YfBrand(
    name: 'yfme',
    light: YfPalette(
      brightness: Brightness.light,
      bg: Color(0xFFF2E9F3),
      surface: Color(0xFFFFFFFF),
      raised: Color(0xFFF9F3FA),
      ink: Color(0xFF240F29),
      inkSoft: Color(0xFF65506B),
      inkFaint: Color(0xFFA08BA6),
      line: Color(0xFFE3D3E6),
      accent: Color(0xFF9C2BB0),
      onAccent: Color(0xFFFFFFFF),
      accentSoft: Color(0xFFF5DAF9),
      accentText: Color(0xFF7B1C8C),
      warn: Color(0xFFB92E1A),
      warnSoft: Color(0xFFFBE0DB),
    ),
    dark: YfPalette(
      brightness: Brightness.dark,
      bg: Color(0xFF150A18),
      surface: Color(0xFF211226),
      raised: Color(0xFF2F1C35),
      ink: Color(0xFFF7EAF9),
      inkSoft: Color(0xFFC5ADCB),
      inkFaint: Color(0xFF80688A),
      line: Color(0xFF452C4D),
      accent: Color(0xFFE79BF5),
      onAccent: Color(0xFF2A0A31),
      accentSoft: Color(0xFF55245F),
      accentText: Color(0xFFF3C2FB),
      warn: Color(0xFFFF8A78),
      warnSoft: Color(0xFF43211F),
    ),
  );

  static const all = [yfdm, yfmp, yfph, yfme];
}

/// Fixed colours for things a person colours themselves (deck buttons,
/// presets, sound pads). The same in light and dark.
enum YfSwatch {
  cobalt(Color(0xFF2C4BE8), Color(0xFFFFFFFF)),
  night(Color(0xFF0E1530), Color(0xFFFFFFFF)),
  sun(Color(0xFFFFD166), Color(0xFF0E1530)),
  brick(Color(0xFFC5341F), Color(0xFFFFFFFF)),
  pine(Color(0xFF1F7A6D), Color(0xFFFFFFFF)),
  plum(Color(0xFF4B3A8C), Color(0xFFFFFFFF)),
  apricot(Color(0xFFF2A86B), Color(0xFF0E1530)),
  mist(Color(0xFFC7D2FF), Color(0xFF0E1530));

  const YfSwatch(this.color, this.on);
  final Color color;

  /// Text and icons on top of [color].
  final Color on;
}

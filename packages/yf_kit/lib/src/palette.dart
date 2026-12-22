import 'package:material_ui/material_ui.dart';

import 'tokens.dart';

/// Every colour a screen may use. Read it with `context.yf`; screens never
/// write a colour literal.
@immutable
class YfPalette extends ThemeExtension<YfPalette> {
  const YfPalette({
    required this.brightness,
    required this.bg,
    required this.surface,
    required this.raised,
    required this.ink,
    required this.inkSoft,
    required this.inkFaint,
    required this.line,
    required this.accent,
    required this.onAccent,
    required this.accentSoft,
    required this.accentText,
    required this.warn,
    required this.warnSoft,
  });

  final Brightness brightness;

  /// The page. Tinted towards the app's own hue, never plain grey.
  final Color bg;

  /// Cards.
  final Color surface;

  /// Quiet buttons and wells inside a card.
  final Color raised;

  final Color ink;
  final Color inkSoft;

  /// Decoration only (chevrons, empty-state art). Too faint for text.
  final Color inkFaint;
  final Color line;

  /// The app's own colour: the one loud button, the selected item, progress.
  final Color accent;
  final Color onAccent;

  /// Icon badges and pills, with [accentText] on top.
  final Color accentSoft;
  final Color accentText;

  /// Stop, delete, live.
  final Color warn;
  final Color warnSoft;

  bool get isDark => brightness == Brightness.dark;

  /// The wave of [Tide], drawn over [surface].
  Color get tide => accent.withValues(alpha: isDark ? 0.18 : 0.13);

  /// The track of a switch that is off.
  Color get off => Color.lerp(line, inkFaint, isDark ? 0.35 : 0.75)!;

  @override
  YfPalette copyWith({
    Color? bg,
    Color? surface,
    Color? raised,
    Color? ink,
    Color? inkSoft,
    Color? inkFaint,
    Color? line,
    Color? accent,
    Color? onAccent,
    Color? accentSoft,
    Color? accentText,
    Color? warn,
    Color? warnSoft,
  }) => YfPalette(
    brightness: brightness,
    bg: bg ?? this.bg,
    surface: surface ?? this.surface,
    raised: raised ?? this.raised,
    ink: ink ?? this.ink,
    inkSoft: inkSoft ?? this.inkSoft,
    inkFaint: inkFaint ?? this.inkFaint,
    line: line ?? this.line,
    accent: accent ?? this.accent,
    onAccent: onAccent ?? this.onAccent,
    accentSoft: accentSoft ?? this.accentSoft,
    accentText: accentText ?? this.accentText,
    warn: warn ?? this.warn,
    warnSoft: warnSoft ?? this.warnSoft,
  );

  @override
  YfPalette lerp(YfPalette? other, double t) {
    if (other == null) return this;
    Color l(Color a, Color b) => Color.lerp(a, b, t)!;
    return YfPalette(
      brightness: t < 0.5 ? brightness : other.brightness,
      bg: l(bg, other.bg),
      surface: l(surface, other.surface),
      raised: l(raised, other.raised),
      ink: l(ink, other.ink),
      inkSoft: l(inkSoft, other.inkSoft),
      inkFaint: l(inkFaint, other.inkFaint),
      line: l(line, other.line),
      accent: l(accent, other.accent),
      onAccent: l(onAccent, other.onAccent),
      accentSoft: l(accentSoft, other.accentSoft),
      accentText: l(accentText, other.accentText),
      warn: l(warn, other.warn),
      warnSoft: l(warnSoft, other.warnSoft),
    );
  }
}

extension YfContext on BuildContext {
  YfPalette get yf => Theme.of(this).extension<YfPalette>()!;

  /// True when the person asked their system for less motion.
  bool get yfCalm => MediaQuery.maybeDisableAnimationsOf(this) ?? false;

  /// True when there is room for a sidebar.
  bool get yfWide => MediaQuery.sizeOf(this).width >= YfSize.wide;
}

/// WCAG contrast between two solid colours, 1 to 21.
double yfContrast(Color a, Color b) {
  final x = a.computeLuminance(), y = b.computeLuminance();
  return ((x > y ? x : y) + 0.05) / ((x > y ? y : x) + 0.05);
}

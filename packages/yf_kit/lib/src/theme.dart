import 'package:material_ui/material_ui.dart';

import 'palette.dart';
import 'tokens.dart';
import 'type.dart';

/// The Flutter theme for a palette, so plain Material widgets match the kit.
ThemeData yfTheme(YfPalette p) {
  final scheme = ColorScheme(
    brightness: p.brightness,
    primary: p.accent,
    onPrimary: p.onAccent,
    primaryContainer: p.accentSoft,
    onPrimaryContainer: p.accentText,
    secondary: p.accent,
    onSecondary: p.onAccent,
    error: p.warn,
    onError: p.isDark ? p.bg : p.surface,
    errorContainer: p.warnSoft,
    onErrorContainer: p.warn,
    surface: p.surface,
    onSurface: p.ink,
    onSurfaceVariant: p.inkSoft,
    surfaceContainerLowest: p.bg,
    surfaceContainerLow: p.surface,
    surfaceContainer: p.surface,
    surfaceContainerHigh: p.raised,
    surfaceContainerHighest: p.raised,
    outline: p.line,
    outlineVariant: p.line,
    inverseSurface: p.ink,
    onInverseSurface: p.bg,
  );
  RoundedRectangleBorder round(double r) =>
      RoundedRectangleBorder(borderRadius: BorderRadius.circular(r));
  return ThemeData(
    useMaterial3: true,
    brightness: p.brightness,
    colorScheme: scheme,
    scaffoldBackgroundColor: p.bg,
    canvasColor: p.bg,
    fontFamily: yfFont,
    textTheme: TextTheme(
      displayLarge: YfType.big,
      displayMedium: YfType.display,
      headlineLarge: YfType.headline,
      headlineMedium: YfType.headline,
      headlineSmall: YfType.heading,
      titleLarge: YfType.title,
      titleMedium: YfType.strong,
      titleSmall: YfType.strong,
      bodyLarge: YfType.body,
      bodyMedium: YfType.body,
      bodySmall: YfType.caption,
      labelLarge: YfType.strong,
      labelMedium: YfType.caption,
      labelSmall: YfType.small,
    ).apply(bodyColor: p.ink, displayColor: p.ink),
    splashFactory: InkSparkle.splashFactory,
    extensions: [p],
    iconTheme: IconThemeData(color: p.ink, size: 22),
    dividerTheme: DividerThemeData(color: p.line, thickness: 1, space: 1),
    textSelectionTheme: TextSelectionThemeData(
      cursorColor: p.accent,
      selectionColor: p.accent.withValues(alpha: 0.28),
      selectionHandleColor: p.accent,
    ),
    inputDecorationTheme: InputDecorationTheme(
      filled: true,
      fillColor: p.raised,
      hintStyle: YfType.body.copyWith(color: p.inkSoft),
      contentPadding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
      border: OutlineInputBorder(
        borderRadius: BorderRadius.circular(YfRadii.quiet),
        borderSide: BorderSide.none,
      ),
      focusedBorder: OutlineInputBorder(
        borderRadius: BorderRadius.circular(YfRadii.quiet),
        borderSide: BorderSide(color: p.accent, width: 2),
      ),
    ),
    switchTheme: SwitchThemeData(
      thumbColor: const WidgetStatePropertyAll(Color(0xFFFFFFFF)),
      trackColor: WidgetStateProperty.resolveWith(
        (s) => s.contains(WidgetState.selected) ? p.accent : p.off,
      ),
      trackOutlineColor: const WidgetStatePropertyAll(Colors.transparent),
      // A blank icon keeps the thumb the same size on and off.
      thumbIcon: const WidgetStatePropertyAll(Icon(null)),
    ),
    sliderTheme: SliderThemeData(
      trackHeight: 6,
      activeTrackColor: p.accent,
      inactiveTrackColor: p.line,
      thumbColor: p.accent,
      overlayColor: p.accent.withValues(alpha: 0.12),
      thumbShape: _RingThumb(p.surface),
      overlayShape: const RoundSliderOverlayShape(overlayRadius: 18),
      trackShape: const RoundedRectSliderTrackShape(),
      tickMarkShape: SliderTickMarkShape.noTickMark,
      showValueIndicator: ShowValueIndicator.never,
    ),
    progressIndicatorTheme: ProgressIndicatorThemeData(
      color: p.accent,
      linearTrackColor: p.line,
      circularTrackColor: Colors.transparent,
    ),
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: p.surface,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      modalElevation: 0,
      shape: const RoundedRectangleBorder(
        borderRadius: BorderRadius.vertical(top: Radius.circular(YfRadii.sheet)),
      ),
    ),
    dialogTheme: DialogThemeData(
      backgroundColor: p.surface,
      surfaceTintColor: Colors.transparent,
      elevation: 0,
      shape: round(YfRadii.sheet),
      titleTextStyle: YfType.heading.copyWith(color: p.ink),
      contentTextStyle: YfType.body.copyWith(color: p.inkSoft),
    ),
    popupMenuTheme: PopupMenuThemeData(
      color: p.surface,
      surfaceTintColor: Colors.transparent,
      textStyle: YfType.strong.copyWith(color: p.ink),
      shape: round(YfRadii.primary),
    ),
    tooltipTheme: TooltipThemeData(
      waitDuration: const Duration(milliseconds: 500),
      decoration: BoxDecoration(color: p.ink, borderRadius: BorderRadius.circular(YfRadii.pill)),
      textStyle: YfType.caption.copyWith(color: p.bg),
    ),
    snackBarTheme: SnackBarThemeData(
      backgroundColor: p.ink,
      contentTextStyle: YfType.strong.copyWith(color: p.bg),
      actionTextColor: p.isDark ? p.onAccent : p.accentSoft,
      behavior: SnackBarBehavior.floating,
      shape: round(YfRadii.quiet),
      elevation: 0,
    ),
    scrollbarTheme: ScrollbarThemeData(
      thumbColor: WidgetStatePropertyAll(p.inkFaint.withValues(alpha: 0.6)),
      radius: const Radius.circular(6),
      thickness: const WidgetStatePropertyAll(6),
    ),
  );
}

/// The slider's knob: the accent with a ring in the card's colour.
class _RingThumb extends SliderComponentShape {
  const _RingThumb(this.ring);
  final Color ring;

  @override
  Size getPreferredSize(bool isEnabled, bool isDiscrete) => const Size.square(22);

  @override
  void paint(
    PaintingContext context,
    Offset center, {
    required Animation<double> activationAnimation,
    required Animation<double> enableAnimation,
    required bool isDiscrete,
    required TextPainter labelPainter,
    required RenderBox parentBox,
    required SliderThemeData sliderTheme,
    required TextDirection textDirection,
    required double value,
    required double textScaleFactor,
    required Size sizeWithOverflow,
  }) {
    context.canvas
      ..drawCircle(center, 11, Paint()..color = ring)
      ..drawCircle(center, 8, Paint()..color = sliderTheme.thumbColor!);
  }
}

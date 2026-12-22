import 'package:flutter/painting.dart';

/// The family font, Bricolage Grotesque. Display sizes run narrow and heavy;
/// reading sizes run wide and light.
const yfFont = 'packages/yf_kit/Bricolage';

abstract final class YfType {
  static TextStyle make(
    double size,
    double weight, {
    double width = 100,
    double height = 1.3,
    double tracking = 0,
    bool tabular = false,
  }) => TextStyle(
    fontFamily: yfFont,
    fontSize: size,
    height: height,
    letterSpacing: tracking,
    fontWeight: FontWeight.values[((weight / 100).round() - 1).clamp(0, 8)],
    fontVariations: [
      FontVariation('wght', weight),
      FontVariation('wdth', width),
      FontVariation('opsz', size.clamp(12, 96).toDouble()),
    ],
    fontFeatures: tabular ? const [FontFeature.tabularFigures()] : null,
  );

  /// One huge value: a clock, a percentage.
  static final big = make(64, 720, width: 78, height: 0.95, tracking: -2);

  /// The one sentence a page opens with.
  static final display = make(44, 760, width: 78, height: 0.98, tracking: -1.2);
  static final headline = make(28, 700, width: 82, height: 1.05, tracking: -0.6);
  static final heading = make(22, 690, width: 84, height: 1.1, tracking: -0.4);
  static final title = make(19, 640, width: 90, height: 1.2, tracking: -0.2);
  static final body = make(15, 430, height: 1.4);
  static final strong = make(15, 600, height: 1.35);
  static final caption = make(13, 460, height: 1.35, tracking: 0.05);
  static final small = make(12, 560, height: 1.2, tracking: 0.1);
  static final number = make(17, 680, width: 80, tabular: true);
  static final numberSmall = make(13, 520, tabular: true);
}

/// Changes the weight of a [YfType] style. `copyWith(fontWeight:)` alone does
/// nothing, because the font takes its weight from the `wght` axis.
extension YfTypeWeight on TextStyle {
  TextStyle weight(double w) => copyWith(
    fontWeight: FontWeight.values[((w / 100).round() - 1).clamp(0, 8)],
    fontVariations: [
      for (final v in fontVariations ?? const <FontVariation>[])
        if (v.axis != 'wght') v,
      FontVariation('wght', w),
    ],
  );
}

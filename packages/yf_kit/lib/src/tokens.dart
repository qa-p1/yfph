import 'package:flutter/animation.dart';

/// Gaps and paddings, on a 4-point grid.
abstract final class YfSpace {
  static const double xs = 4;
  static const double s = 8;
  static const double m = 12;
  static const double l = 16;
  static const double xl = 20;
  static const double xxl = 28;

  /// Between two cards, and between two buttons in a grid.
  static const double cards = 10;

  /// Between the blocks of a page.
  static const double blocks = 14;
}

/// Corner sizes. Bigger things have rounder corners.
abstract final class YfRadii {
  static const double pill = 10;
  static const double badge = 14;
  static const double chip = 14;
  static const double quiet = 16;
  static const double primary = 18;
  static const double card = 22;
  static const double picture = 26;
  static const double sheet = 28;
}

/// Sizes that have to match between screens.
abstract final class YfSize {
  /// Nothing tappable is smaller than this.
  static const double minTap = 44;
  static const double primary = 58;
  static const double quiet = 50;
  static const double chip = 44;
  static const double badge = 40;

  /// Phone pages stop growing here and centre themselves.
  static const double pageMax = 560;

  /// From this width on, the app shows a sidebar.
  static const double wide = 860;
  static const double sidebar = 208;
}

/// Durations and curves.
abstract final class YfMotion {
  static const press = Duration(milliseconds: 110);
  static const quick = Duration(milliseconds: 160);
  static const standard = Duration(milliseconds: 240);
  static const tide = Duration(milliseconds: 450);
  static const wave = Duration(milliseconds: 2600);

  static const Curve curve = Cubic(0.2, 0, 0, 1);

  /// Overshoots a little: a selection landing, a switch flipping.
  static const Curve spring = Cubic(0.32, 1.28, 0.42, 1);

  /// Letting go of something you dragged.
  static final SpringDescription release = SpringDescription.withDampingRatio(
    mass: 1,
    stiffness: 380,
    ratio: 0.72,
  );
}

import 'package:flutter/gestures.dart';

/// How hard a pad was hit, from 0 to 1.
///
/// Some phones feel the force. Others only know how large the finger is, and that differs from phone
/// to phone and from finger to finger, so the range is learned while playing. Where nothing is
/// known, every hit is equally strong.
class TouchForce {
  static const _always = 0.85;
  double? _least, _most;

  double of(PointerDownEvent e) {
    if (e.pressureMax > 1.01 && e.pressure > 0) {
      return (0.35 + e.pressure / e.pressureMax * 1.3).clamp(0.35, 1.0);
    }
    final size = e.radiusMajor;
    if (size <= 0) return _always;
    final least = _least = size < (_least ?? size) ? size : _least ?? size;
    final most = _most = size > (_most ?? size) ? size : _most ?? size;
    if (most < least * 1.3) return _always;
    return 0.4 + (size - least) / (most - least) * 0.6;
  }
}

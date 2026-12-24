import 'dart:async';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:sensors_plus/sensors_plus.dart';
import 'package:yfph/core/air_mouse.dart';

/// Listens to how the phone is moved, while something wants it. Tests push their own moves in.
class AirPointing {
  AirPointing(this.onMove);

  /// By how much the phone was turned, in radians.
  final void Function(Offset by) onMove;

  StreamSubscription<Object?>? _turn;
  StreamSubscription<Object?>? _down;
  (double, double, double) _gravity = (0, 9.8, 0);
  DateTime? _last;

  static bool get possible =>
      defaultTargetPlatform == TargetPlatform.android ||
      defaultTargetPlatform == TargetPlatform.iOS;

  bool get running => _turn != null;

  void start() {
    if (running || !possible) return;
    _last = null;
    _down = accelerometerEventStream(samplingPeriod: SensorInterval.gameInterval).listen((e) {
      // The hand shakes, the earth does not.
      double mix(double old, double now) => old + (now - old) * 0.12;
      _gravity = (mix(_gravity.$1, e.x), mix(_gravity.$2, e.y), mix(_gravity.$3, e.z));
    }, onError: (Object _) {});
    _turn = gyroscopeEventStream(samplingPeriod: SensorInterval.gameInterval).listen((e) {
      final now = DateTime.now();
      final last = _last;
      _last = now;
      if (last == null) return;
      final took = (now.difference(last).inMicroseconds / 1e6).clamp(0.0, 0.1);
      final by = pointed(turn: (e.x, e.y, e.z), gravity: _gravity, seconds: took);
      if (by != Offset.zero) onMove(by);
    }, onError: (Object _) {});
  }

  void stop() {
    unawaited(_turn?.cancel());
    unawaited(_down?.cancel());
    _turn = _down = null;
  }
}

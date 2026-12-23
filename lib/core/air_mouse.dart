import 'dart:ui';

/// Air mouse gyro-to-pointer processor (G3):
/// - Ignores hand shake under 0.5 deg/s
/// - Stops pointer motion after 300 ms of stillness
class AirMouse {
  AirMouse({this.sensitivity = 18.0, this.shakeFloorDegPerSec = 0.5});

  double sensitivity;
  double shakeFloorDegPerSec;

  Duration? _stillSince;
  bool _stopped = true;

  bool get isStopped => _stopped;

  /// Feeds yaw/pitch angular rates in degrees per second at timestamp [at].
  /// Returns `(dx, dy)` pixel delta, or `Offset.zero` while shaking below 0.5°/s or after 300 ms still.
  Offset feed({
    required double yawDegPerSec,
    required double pitchDegPerSec,
    required Duration at,
  }) {
    final moving =
        yawDegPerSec.abs() >= shakeFloorDegPerSec || pitchDegPerSec.abs() >= shakeFloorDegPerSec;
    if (!moving) {
      _stillSince ??= at;
      if (at - _stillSince! >= const Duration(milliseconds: 300)) {
        _stopped = true;
      }
      return Offset.zero;
    }
    _stillSince = null;
    _stopped = false;
    final dx = (yawDegPerSec / 45.0) * sensitivity;
    final dy = (-pitchDegPerSec / 45.0) * sensitivity;
    return Offset(dx, dy);
  }

  void reset() {
    _stillSince = null;
    _stopped = true;
  }
}

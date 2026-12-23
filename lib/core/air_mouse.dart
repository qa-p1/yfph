import 'dart:math' as math;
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

/// How a phone in the hand points, however it is held: left and right is turning around the line
/// that points up, which gravity gives, and up and down is lifting its top.
///
/// Turning is in radians a second and gravity in metres per second squared, as the sensors give
/// them. The result is in radians, right and down positive.
Offset pointed({
  required (double, double, double) turn,
  required (double, double, double) gravity,
  required double seconds,
}) {
  final (gx, gy, gz) = gravity;
  final long = math.sqrt(gx * gx + gy * gy + gz * gz);
  if (long < 1) return Offset.zero;
  final (tx, ty, tz) = turn;
  final left = (tx * gx + ty * gy + tz * gz) / long;
  // A hand is never quite still.
  double calm(double v) => v.abs() < 0.012 ? 0 : v;
  return Offset(-calm(left), -calm(tx)) * seconds;
}

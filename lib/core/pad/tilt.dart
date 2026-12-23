import 'dart:math' as math;
import 'dart:ui';

/// Pure-Dart gyroscope reading (rad/s) matching `sensors_plus` shape without platform lock-in.
class GyroReading {
  const GyroReading(this.x, this.y, this.z);
  final double x;
  final double y;
  final double z;
}

/// Pure-Dart accelerometer reading (m/s^2) matching `sensors_plus` shape.
class AccelReading {
  const AccelReading(this.x, this.y, this.z);
  final double x;
  final double y;
  final double z;
}

/// Tilt-to-aim and tilt-to-steer sensor math (G2).
class Tilt {
  Tilt({this.aimSensitivity = 1.0, this.maxSteerDegrees = 45.0, this.restAngleDegrees = 0.0});

  double aimSensitivity;
  double maxSteerDegrees;
  double restAngleDegrees;

  /// Converts gyroscope angular velocity into aim delta `(dx, dy)` in normalized stick units.
  Offset aim(GyroReading e) {
    const deadRad = 0.015; // ~0.85 deg/s hand-jitter floor
    final dx = e.y.abs() < deadRad ? 0.0 : (e.y * aimSensitivity).clamp(-1.0, 1.0);
    final dy = e.x.abs() < deadRad ? 0.0 : (-e.x * aimSensitivity).clamp(-1.0, 1.0);
    return Offset(dx, dy);
  }

  /// Converts landscape accelerometer gravity vector into steering in `[-1.0, 1.0]`.
  /// Resting hold (`restAngleDegrees`) returns `0.0`; `±maxSteerDegrees` returns `±1.0`.
  double steer(AccelReading e) {
    final deg = math.atan2(e.y, e.x) * (180.0 / math.pi) - restAngleDegrees;
    if (deg.abs() < 1.5) return 0.0;
    return (deg / maxSteerDegrees).clamp(-1.0, 1.0);
  }

  /// Calibrates the current resting hold as straight ahead (`0.0`).
  void calibrateRest(AccelReading e) {
    restAngleDegrees = math.atan2(e.y, e.x) * (180.0 / math.pi);
  }
}

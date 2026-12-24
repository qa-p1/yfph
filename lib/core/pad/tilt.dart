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

  /// How the phone is turned while it is held: which side of it is up.
  bool rightSideUp = true;

  /// Converts how fast the phone turns into a push of the aiming stick, right and down positive.
  /// The phone is held sideways.
  Offset aim(GyroReading e) {
    const deadRad = 0.015; // ~0.85 deg/s hand-jitter floor
    final side = rightSideUp ? 1.0 : -1.0;
    double push(double v) => v.abs() < deadRad ? 0 : (v * aimSensitivity).clamp(-1.0, 1.0);
    return Offset(push(-e.x * side), push(e.y * side));
  }

  /// Converts landscape accelerometer gravity vector into steering in `[-1.0, 1.0]`.
  /// Resting hold (`restAngleDegrees`) returns `0.0`; `±maxSteerDegrees` returns `±1.0`.
  double steer(AccelReading e) {
    final deg = degrees(e);
    if (deg.abs() < 1.5) return 0.0;
    return (deg / maxSteerDegrees).clamp(-1.0, 1.0);
  }

  /// How far the phone is turned from its resting hold, right positive, from -180 to 180.
  double degrees(AccelReading e) {
    final deg = math.atan2(e.y, e.x) * (180.0 / math.pi) - restAngleDegrees;
    return (deg + 540) % 360 - 180;
  }

  /// Calibrates the current resting hold as straight ahead (`0.0`).
  void calibrateRest(AccelReading e) {
    restAngleDegrees = math.atan2(e.y, e.x) * (180.0 / math.pi);
  }
}

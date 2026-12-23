/// Jog wheel math (K3): emits one tick every 15 degrees and accelerates frame count on faster turns.
class JogWheelMath {
  JogWheelMath({this.degreesPerTick = 15.0});

  final double degreesPerTick;
  double _accumDeg = 0.0;

  /// Feeds a signed angle change in degrees over [dt] and returns how many timeline steps to advance.
  int feed({required double deltaDegrees, required Duration dt}) {
    _accumDeg += deltaDegrees;
    final rawTicks = (_accumDeg / degreesPerTick).truncate();
    if (rawTicks == 0) return 0;
    _accumDeg -= rawTicks * degreesPerTick;

    final secs = dt.inMicroseconds > 0 ? dt.inMicroseconds / 1e6 : 0.016;
    final degPerSec = deltaDegrees.abs() / secs;
    // Smooth acceleration: slow turns step 1 frame/tick, brisk turns 2x, fast flicks 4x.
    final multiplier = degPerSec >= 360.0
        ? 4
        : degPerSec >= 160.0
        ? 2
        : 1;
    return rawTicks * multiplier;
  }

  void reset() {
    _accumDeg = 0.0;
  }
}

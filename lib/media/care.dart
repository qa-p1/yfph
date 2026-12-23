/// Battery and thermal care tier for long phone camera/mic sessions (M8).
enum CareLevel {
  normal,
  save,
  cool;

  /// One-line plain explanation shown on the Camera page while throttled.
  String? get notice => switch (this) {
    CareLevel.normal => null,
    CareLevel.save => 'Battery low — switched to 720p30 to save power.',
    CareLevel.cool => 'Phone warm — switched to 720p24 and turned torch off.',
  };

  /// Target camera overrides for this care level (`null` when normal).
  Map<String, Object?>? get cameraOverrides => switch (this) {
    CareLevel.normal => null,
    CareLevel.save => const {'res': 720, 'fps': 30},
    CareLevel.cool => const {'res': 720, 'fps': 24, 'torch': false},
  };
}

/// Evaluates battery & heat care with hysteresis and a 2-minute cool-down recovery (M8):
/// - `cool` when `hot == true` (720p24, torch off); stays at least 2 minutes after cooling down.
/// - `save` when `!charging && battery < 20`; exits `save` only once `charging || battery >= 23`
///   so flickering between 19% and 21% never flips modes back and forth.
class Care {
  Care({DateTime Function()? clock, this.recoveryDelay = const Duration(minutes: 2)})
    : _clock = clock ?? DateTime.now;

  final DateTime Function() _clock;
  final Duration recoveryDelay;

  CareLevel _current = CareLevel.normal;
  DateTime? _normalSince;

  CareLevel get current => _current;

  CareLevel level(int battery, bool charging, bool hot) {
    final now = _clock();

    if (hot) {
      _current = CareLevel.cool;
      _normalSince = null;
      return _current;
    }

    // Battery hysteresis: enter `save` below 20% while unplugged; exit only when charging or >= 23%.
    final wantsSave = !charging && (_current == CareLevel.save ? battery < 23 : battery < 20);

    if (_current == CareLevel.cool) {
      // Wait 2 full minutes of normal thermal conditions before stepping back up.
      _normalSince ??= now;
      if (now.difference(_normalSince!) < recoveryDelay) {
        return CareLevel.cool;
      }
      _normalSince = null;
      _current = wantsSave ? CareLevel.save : CareLevel.normal;
      return _current;
    }

    if (wantsSave) {
      _current = CareLevel.save;
      _normalSince = null;
      return _current;
    }

    if (_current == CareLevel.save) {
      // If plugged in, return immediately once recovery window elapsed or right away on charge.
      if (charging) {
        _current = CareLevel.normal;
        _normalSince = null;
        return _current;
      }
      _normalSince ??= now;
      if (now.difference(_normalSince!) < recoveryDelay) {
        return CareLevel.save;
      }
      _current = CareLevel.normal;
      _normalSince = null;
    }

    return _current;
  }
}

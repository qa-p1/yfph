/// Deterministic teleprompter scroll engine supporting constant speed (lines/min)
/// and voice-gated scrolling that stops within 400 ms of silence (V2).
class PrompterScroll {
  PrompterScroll({
    this.linesPerMinute = 24.0,
    this.lineHeightPx = 44.0,
    this.voiceGated = false,
    this.speechThreshold = 0.08,
    this.silenceStopDelay = const Duration(milliseconds: 400),
    double initialPosition = 0.0,
  }) : _position = initialPosition;

  double linesPerMinute;
  double lineHeightPx;
  bool voiceGated;
  final double speechThreshold;
  final Duration silenceStopDelay;

  double _position;
  Duration? _lastTick;
  Duration? _lastSpeechAt;
  bool _running = false;
  double _lastLevel = 0.0;

  double get currentPosition => _position;
  bool get isRunning => _running;

  void start() => _running = true;
  void pause() => _running = false;
  void jumpTo(double px) => _position = px.clamp(0.0, double.infinity);

  /// Feeds latest microphone level (0..1) for voice-gated scrolling.
  void hear(double level, {Duration? at}) {
    _lastLevel = level.clamp(0.0, 1.0);
    if (_lastLevel >= speechThreshold) {
      _lastSpeechAt = at ?? _lastTick ?? Duration.zero;
    }
  }

  /// Advances scroll position to timestamp [t] and returns the updated offset in pixels.
  double position(Duration t) {
    final prev = _lastTick;
    _lastTick = t;
    if (prev == null || !_running) return _position;
    final dtSec = (t - prev).inMicroseconds / 1_000_000.0;
    if (dtSec <= 0) return _position;

    if (voiceGated) {
      if (_lastLevel >= speechThreshold) {
        _lastSpeechAt = t;
      }
      final lastVoice = _lastSpeechAt;
      if (lastVoice == null || (t - lastVoice) >= silenceStopDelay) {
        return _position;
      }
    }

    final pxPerSec = (linesPerMinute / 60.0) * lineHeightPx;
    _position += pxPerSec * dtSec;
    return _position;
  }

  /// Estimates total reading time for [scriptText] at the current [linesPerMinute].
  Duration estimateDuration(String scriptText) {
    final words = scriptText.trim().split(RegExp(r'\s+')).where((w) => w.isNotEmpty).length;
    final lines = (words / 7.0).clamp(1.0, 10000.0);
    final seconds = ((lines / linesPerMinute.clamp(4.0, 120.0)) * 60.0).round();
    return Duration(seconds: seconds);
  }
}

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:yfph/core/phone_system.dart';

/// How long the talk runs. It goes on when the page is left, and buzzes before the end.
class TalkTimer extends ChangeNotifier {
  TalkTimer({PhoneSystem? system}) : _system = system ?? PhoneSystem.instance;

  static final TalkTimer instance = TalkTimer();

  final PhoneSystem _system;
  final _watch = Stopwatch();
  Timer? _tick;
  bool _buzzed = false;

  /// The whole length. The buzz comes [warn] before its end.
  Duration length = const Duration(minutes: 30);
  bool buzz = true;
  static const warn = Duration(minutes: 5);

  Duration get elapsed => _watch.elapsed;
  bool get running => _watch.isRunning;

  /// Less than five minutes are left.
  bool get late => elapsed >= length - warn;

  void start() {
    _watch.start();
    _tick ??= Timer.periodic(const Duration(seconds: 1), (_) => _second(elapsed));
    notifyListeners();
  }

  void pause() {
    _watch.stop();
    _tick?.cancel();
    _tick = null;
    notifyListeners();
  }

  void reset() {
    _watch.reset();
    _buzzed = false;
    notifyListeners();
  }

  void set({Duration? length, bool? buzz}) {
    this.length = length ?? this.length;
    this.buzz = buzz ?? this.buzz;
    _buzzed = late;
    notifyListeners();
  }

  void _second(Duration now) {
    if (buzz && !_buzzed && now >= length - warn && now < length) {
      _buzzed = true;
      unawaited(_shake());
    }
    notifyListeners();
  }

  Future<void> _shake() async {
    for (var i = 0; i < 3; i++) {
      await _system.call<void>('vibrate', const {'small': 0, 'large': 255, 'scale': 100.0});
      await Future<void>.delayed(const Duration(milliseconds: 350));
      await _system.call<void>('vibrate', const {'small': 0, 'large': 0, 'scale': 100.0});
      await Future<void>.delayed(const Duration(milliseconds: 200));
    }
  }

  @visibleForTesting
  void pretend(Duration now) => _second(now);

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  static String clock(Duration d) {
    String two(int n) => n.toString().padLeft(2, '0');
    final h = d.inHours;
    return '${h > 0 ? '$h:' : ''}${two(d.inMinutes % 60)}:${two(d.inSeconds % 60)}';
  }
}

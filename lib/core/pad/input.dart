import 'dart:math' as math;
import 'dart:ui';

import 'package:yfph/core/pad/state.dart';

/// What the fingers and the tilt do right now, put together into one controller.
///
/// Every finger is counted, so two parts that press the same button do not let go of it early.
class PadInput {
  static const buttons = {
    'a': PadButtons.a,
    'b': PadButtons.b,
    'x': PadButtons.x,
    'y': PadButtons.y,
    'lb': PadButtons.lb,
    'rb': PadButtons.rb,
    'back': PadButtons.back,
    'start': PadButtons.start,
    'guide': PadButtons.guide,
    'lThumb': PadButtons.lThumb,
    'rThumb': PadButtons.rThumb,
    'dpadUp': PadButtons.dpadUp,
    'dpadDown': PadButtons.dpadDown,
    'dpadLeft': PadButtons.dpadLeft,
    'dpadRight': PadButtons.dpadRight,
  };

  final Map<Object, Set<String>> _held = {};
  Offset _left = Offset.zero;
  Offset _right = Offset.zero;
  Offset _eight = Offset.zero;
  Offset _aim = Offset.zero;
  double _steer = 0;
  double _slide = 0;
  final Map<String, double> _levels = {};

  /// Part [who] now presses exactly [what]. Names are those of [buttons], and `lt` and `rt`.
  void press(Object who, Set<String> what) {
    if (what.isEmpty) {
      _held.remove(who);
    } else {
      _held[who] = what;
    }
  }

  bool isDown(String name) => _held.values.any((s) => s.contains(name));

  /// A stick at [at], right and down positive, at most 1 long. `eight` is the arcade lever: it
  /// clicks into eight directions and moves the left stick and the cross together.
  void stick(String which, Offset at) {
    final d = at.distance;
    final v = d > 1 ? at / d : at;
    switch (which) {
      case 'right':
        _right = v;
      case 'eight':
        _eight = v.distance < 0.35 ? Offset.zero : _snapped(v);
      default:
        _left = v;
    }
  }

  static Offset _snapped(Offset v) {
    final step = (v.direction / (math.pi / 4)).round() * (math.pi / 4);
    final x = math.cos(step);
    final y = math.sin(step);
    return Offset(x.abs() < 0.1 ? 0 : x, y.abs() < 0.1 ? 0 : y);
  }

  /// Pedals and throttles: `lt`, `rt` or a button's name, from 0 to 1. A button counts as pressed
  /// from the middle on.
  void level(String which, double v) => _levels[which] = v.clamp(0.0, 1.0);

  /// Tilt aiming adds to the right stick.
  void aim(Offset push) => _aim = push;

  /// The wheel turns the left stick, from -1 to 1.
  void steer(double v) => _steer = v.clamp(-1.0, 1.0);

  /// A sideways slider for the right stick, as the yaw of a plane.
  void slide(double v) => _slide = v.clamp(-1.0, 1.0);

  void letGo() {
    _held.clear();
    _levels.clear();
    _left = _right = _eight = _aim = Offset.zero;
    _steer = _slide = 0;
  }

  PadState get state {
    var bits = 0;
    for (final s in _held.values) {
      for (final n in s) {
        bits |= buttons[n] ?? 0;
      }
    }
    for (final l in _levels.entries) {
      if (l.value > 0.5) bits |= buttons[l.key] ?? 0;
    }
    if (_eight.dy < -0.1) bits |= PadButtons.dpadUp;
    if (_eight.dy > 0.1) bits |= PadButtons.dpadDown;
    if (_eight.dx < -0.1) bits |= PadButtons.dpadLeft;
    if (_eight.dx > 0.1) bits |= PadButtons.dpadRight;
    int axis(double v) => (v.clamp(-1.0, 1.0) * 32767).round();
    int trigger(String n) => isDown(n) ? 255 : ((_levels[n] ?? 0) * 255).round();
    return PadState(
      buttons: bits,
      lx: axis(_left.dx + _eight.dx + _steer),
      ly: axis(-(_left.dy + _eight.dy)),
      rx: axis(_right.dx + _aim.dx + _slide),
      ry: axis(-(_right.dy + _aim.dy)),
      lt: trigger('lt'),
      rt: trigger('rt'),
    );
  }
}

/// The part of the cross or the four buttons under a finger at [at], from -1 to 1 around the
/// middle. On the cross a finger between two arrows presses both.
Set<String> crossAt(Offset at, {required bool both, required List<String> clockwiseFromTop}) {
  if (at.distance < 0.18 || at.distance > 1.45) return const {};
  final turn = (at.direction / (math.pi / 2) + 5) % 4; // 0 is up, 1 right, 2 down, 3 left.
  final near = turn.round() % 4;
  final off = turn - turn.roundToDouble();
  final names = {clockwiseFromTop[near]};
  if (both && off.abs() > 0.28) names.add(clockwiseFromTop[(near + (off > 0 ? 1 : 3)) % 4]);
  return names;
}

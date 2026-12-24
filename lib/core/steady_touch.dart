import 'package:flutter/gestures.dart';

/// Makes shaky fingers calm for the whole app: a trembling finger does not drag, and a finger that
/// bounces does not tap twice.
class SteadyTouch {
  /// A finger has to go this far before it counts as moved.
  static const slop = 18.0;
  static const bounce = Duration(milliseconds: 220);
  static const near = 48.0;

  final _fingers = <int, _Finger>{};
  final _ignored = <int>{};
  Duration? _lastUp;
  Offset _lastAt = Offset.zero;

  /// What the app should see of [e]. Null: nothing.
  PointerEvent? calm(PointerEvent e) {
    if (e.kind != PointerDeviceKind.touch) return e;
    switch (e) {
      case PointerDownEvent():
        final up = _lastUp;
        if (up != null && e.timeStamp - up < bounce && (e.position - _lastAt).distance < near) {
          _ignored.add(e.pointer);
          return null;
        }
        _fingers[e.pointer] = _Finger(e.position);
        return e;
      case PointerMoveEvent():
        if (_ignored.contains(e.pointer)) return null;
        final f = _fingers[e.pointer];
        if (f == null) return e;
        if (f.shift == null) {
          if ((e.position - f.start).distance < slop) return null;
          // It goes on from where it was, without a jump.
          f.shift = e.position - f.start;
          return null;
        }
        return e.copyWith(position: e.position - f.shift!);
      case PointerUpEvent() || PointerCancelEvent():
        if (_ignored.remove(e.pointer)) return null;
        final f = _fingers.remove(e.pointer);
        if (e is PointerUpEvent) {
          _lastUp = e.timeStamp;
          _lastAt = e.position;
        }
        if (f == null) return e;
        return e.copyWith(position: f.shift == null ? f.start : e.position - f.shift!);
      default:
        return e;
    }
  }
}

class _Finger {
  _Finger(this.start);
  final Offset start;
  Offset? shift;
}

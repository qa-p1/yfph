import 'dart:async';
import 'dart:math' as math;
import 'dart:ui';

import 'package:yfph/core/models.dart';

/// Turns touches on a picture of the computer into what a mouse would do there.
///
/// A tap clicks, a hold is the right button, a slide drags. Two fingers scroll, pinch, or tap for
/// the right button.
class ScreenTouch {
  ScreenTouch(this._send, {required this.on, this.onTwo, this.onHold});

  final void Function(InputEvent) _send;

  /// The stream the points belong to, like `remote`.
  final String on;

  /// Two fingers moved: where their middle is, how far it went and how much they spread, in pixels
  /// of the page. True when the page used it to move or zoom its picture.
  final bool Function(Offset mid, Offset moved, double scale)? onTwo;

  /// A long hold became a right click.
  final VoidCallback? onHold;

  static const hold = Duration(milliseconds: 450);
  static const _slop = 9.0;

  final Map<int, _Finger> _fingers = {};
  _What _what = _What.nothing;
  Timer? _holding;
  Offset _mid = Offset.zero;
  double _spread = 0;
  Duration _began = Duration.zero;
  double _travel = 0;
  bool? _zooms;

  /// [at] is the place on the picture, 0 to 1. [px] is the same place on the page.
  void down(int id, Offset at, Offset px, Duration t) {
    _fingers[id] = _Finger(at, px);
    if (_fingers.length == 1) {
      _what = _What.waiting;
      _began = t;
      _point(at);
      _holding?.cancel();
      _holding = Timer(hold, () {
        if (_what != _What.waiting) return;
        _what = _What.done;
        _click(MouseButton.right);
        onHold?.call();
      });
      return;
    }
    if (_fingers.length == 2 && _what == _What.waiting) {
      _holding?.cancel();
      _what = _What.two;
      _zooms = null;
      _travel = 0;
      _keep(_pair());
    }
  }

  void move(int id, Offset at, Offset px, Duration t) {
    final f = _fingers[id];
    if (f == null) return;
    f
      ..at = at
      ..px = px;
    switch (_what) {
      case _What.waiting:
        if ((px - f.startPx).distance < _slop) return;
        _holding?.cancel();
        _what = _What.dragging;
        // The drag begins where the finger came down, not where it is by now.
        _point(f.startAt);
        _send(const ButtonInput(MouseButton.left, down: true));
        _point(at);
      case _What.dragging:
        _point(at);
      case _What.two:
        _two();
      case _What.nothing || _What.done:
        break;
    }
  }

  void _two() {
    if (_fingers.length < 2) return;
    final (mid, spread) = _pair();
    final moved = mid - _mid;
    final grown = spread - _spread;
    _travel += moved.distance + grown.abs();
    if (_zooms == null) {
      if (grown.abs() > 14) {
        _zooms = true;
      } else if (moved.distance > 7) {
        _zooms = false;
      } else {
        return;
      }
    }
    final scale = _zooms! && _spread > 0 ? spread / _spread : 1.0;
    if (!(onTwo?.call(mid, moved, scale) ?? false)) {
      if (_zooms!) {
        _send(ZoomInput(grown / 100));
      } else {
        _send(ScrollInput(moved.dx, moved.dy));
      }
    }
    _keep((mid, spread));
  }

  void up(int id, Duration t) {
    if (_fingers.remove(id) == null) return;
    _holding?.cancel();
    switch (_what) {
      case _What.waiting:
        _click(MouseButton.left);
      case _What.dragging:
        _send(const ButtonInput(MouseButton.left, down: false));
      case _What.two when _zooms == null && _travel < 14:
        if (t - _began < const Duration(milliseconds: 350)) _click(MouseButton.right);
      default:
        break;
    }
    _what = _fingers.isEmpty ? _What.nothing : _What.done;
  }

  /// The system took the fingers away, or a pen came down.
  void cancel() {
    _holding?.cancel();
    if (_what == _What.dragging) _send(const ButtonInput(MouseButton.left, down: false));
    _fingers.clear();
    _what = _What.nothing;
  }

  void _point(Offset at) => _send(PointInput(at.dx.clamp(0.0, 1.0), at.dy.clamp(0.0, 1.0), on: on));

  void _click(MouseButton b) {
    _send(ButtonInput(b, down: true));
    _send(ButtonInput(b, down: false));
  }

  void _keep((Offset, double) pair) {
    _mid = pair.$1;
    _spread = pair.$2;
  }

  (Offset, double) _pair() {
    final [a, b, ...] = _fingers.values.toList(growable: false);
    return ((a.px + b.px) / 2, (a.px - b.px).distance);
  }
}

enum _What { nothing, waiting, dragging, two, done }

class _Finger {
  _Finger(this.startAt, this.startPx) : at = startAt, px = startPx;
  final Offset startAt;
  final Offset startPx;
  Offset at;
  Offset px;
}

/// How a pen should feel.
class PenFeel {
  const PenFeel({this.curve = 0, this.tilt = true, this.pressure = true, this.eraser = false});

  /// -1 needs little force, 0 is even, 1 needs a firm hand for full strength.
  final double curve;
  final bool tilt;
  final bool pressure;

  /// The pen rubs out whichever end is down.
  final bool eraser;

  /// The strength the computer gets for a force of 0 to 1.
  double strength(double force) =>
      pressure ? math.pow(force.clamp(0.0, 1.0), math.pow(2.6, curve)).toDouble() : 1;
}

/// The tilt of a pen in degrees to the right and towards the person, from how far it leans and the
/// direction it points in.
(double, double) penTilt(double lean, double direction) {
  final r = math.sin(lean);
  final z = math.cos(lean);
  double deg(double a) => a * 180 / math.pi;
  return (
    deg(math.atan2(-math.sin(direction) * r, z)),
    deg(math.atan2(math.cos(direction) * r, z)),
  );
}

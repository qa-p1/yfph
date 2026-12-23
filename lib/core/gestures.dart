import 'dart:convert';
import 'dart:math' as math;
import 'dart:ui';

import 'package:yfph/core/models.dart';

/// Touchpad configuration and per-OS gesture shortcut mappings (C3).
class TouchpadSettings {
  const TouchpadSettings({
    this.speed = 1.0,
    this.scroll = 1.0,
    this.natural = true,
    this.tap = true,
    this.target = DeviceKind.windows,
    this.padHeight = 420.0,
    this.gestures,
  });

  final double speed;

  /// How far two fingers scroll, on top of [speed].
  final double scroll;
  final bool natural;
  final bool tap;
  final DeviceKind target;
  final double padHeight;
  final GestureBindings? gestures;

  GestureBindings get effectiveGestures => gestures ?? GestureBindings.defaultsFor(target);
}

/// USB HID key combos triggered by 3- and 4-finger touchpad gestures.
class GestureBindings {
  const GestureBindings({
    required this.switchNext,
    required this.switchPrev,
    required this.allWindows,
    required this.showDesktop,
  });

  final List<int> switchNext;
  final List<int> switchPrev;
  final List<int> allWindows;
  final List<int> showDesktop;

  static GestureBindings fromJsonMap(Map<String, Object?> json, DeviceKind target) {
    final osKey = switch (target) {
      DeviceKind.macos => 'macos',
      DeviceKind.linux => 'linux',
      _ => 'windows',
    };
    final map = (json[osKey] as Map?)?.cast<String, Object?>() ?? const <String, Object?>{};
    List<int> list(String k, List<int> fallback) =>
        (map[k] as List?)?.map((e) => (e as num).toInt()).toList() ?? fallback;
    final def = defaultsFor(target);
    return GestureBindings(
      switchNext: list('switch_next', def.switchNext),
      switchPrev: list('switch_prev', def.switchPrev),
      allWindows: list('all_windows', def.allWindows),
      showDesktop: list('show_desktop', def.showDesktop),
    );
  }

  static GestureBindings fromJsonString(String raw, DeviceKind target) =>
      fromJsonMap((jsonDecode(raw) as Map).cast<String, Object?>(), target);

  static GestureBindings defaultsFor(DeviceKind target) => switch (target) {
    DeviceKind.macos => const GestureBindings(
      switchNext: [0xE3, 0x2B], // Cmd+Tab
      switchPrev: [0xE3, 0xE1, 0x2B], // Cmd+Shift+Tab
      allWindows: [0xE0, 0x52], // Ctrl+Up (Mission Control)
      showDesktop: [0xE3, 0x44], // Cmd+F11
    ),
    DeviceKind.linux => const GestureBindings(
      switchNext: [0xE2, 0x2B], // Alt+Tab
      switchPrev: [0xE2, 0xE1, 0x2B], // Alt+Shift+Tab
      allWindows: [0xE3], // Super
      showDesktop: [0xE3, 0x07], // Super+D
    ),
    _ => const GestureBindings(
      switchNext: [0xE2, 0x2B], // Alt+Tab
      switchPrev: [0xE2, 0xE1, 0x2B], // Alt+Shift+Tab
      allWindows: [0xE3, 0x2B], // Win+Tab
      showDesktop: [0xE3, 0x07], // Win+D
    ),
  };
}

class _Finger {
  _Finger({required this.id, required this.start, required this.downAt, required this.restingZone})
    : current = start,
      lastTime = downAt;

  final int id;
  final Offset start;
  final Duration downAt;
  final bool restingZone;
  Offset current;
  Duration lastTime;
  double maxTravel = 0;

  bool get isRestingThumb => restingZone && maxTravel < 10.0;
}

enum _Mode { idle, pointer, dragging, scroll, zoom, multiSwipe }

/// Stateful multi-touch touchpad gesture recognizer (C3).
class Gestures {
  Gestures(this._send, {required this.settings});

  final void Function(InputEvent) _send;
  TouchpadSettings settings;

  final Map<int, _Finger> _fingers = {};
  _Mode _mode = _Mode.idle;
  int _peakActiveFingers = 0;
  Duration? _gestureStart;
  Duration? _lastSingleTapUp;
  bool _leftHeld = false;
  bool _multiTriggered = false;

  // Two-finger tracking
  double? _initialPinchDist;
  double _lastPinchDist = 0;
  Offset? _lastCentroid;
  Offset _lastScrollVelocity = Offset.zero; // px per second
  Duration? _lastScrollTime;
  Offset? _multiStartCentroid;

  static const _tapMaxDuration = Duration(milliseconds: 180);
  static const _tapMaxDistance = 10.0;
  static const _doubleTapDragWindow = Duration(milliseconds: 250);
  static const _zoomThreshold = 24.0;
  static const _multiSwipeThreshold = 48.0;

  /// Active fingers excluding any stationary thumb resting in the bottom 15% of the pad.
  List<_Finger> get _activeFingers {
    final all = _fingers.values.toList(growable: false);
    if (all.length <= 1) return all;
    final nonThumb = all.where((f) => !f.isRestingThumb).toList(growable: false);
    return nonThumb.isEmpty ? all : nonThumb;
  }

  /// Speed multiplier: 1.0 at slow speeds, scaling smoothly up to 3.0 at 1200 px/s,
  /// multiplied by `settings.speed`.
  double speedMultiplier(double speedPxPerSec) {
    final t = (speedPxPerSec / 1200.0).clamp(0.0, 1.0);
    return (1.0 + 2.0 * t) * settings.speed;
  }

  void down(int id, Offset p, Duration t) {
    final resting = settings.padHeight > 0 && p.dy >= settings.padHeight * 0.85;
    _fingers[id] = _Finger(id: id, start: p, downAt: t, restingZone: resting);

    final active = _activeFingers;
    if (_fingers.length == 1) {
      _gestureStart = t;
      _peakActiveFingers = 1;
      _multiTriggered = false;
      _initialPinchDist = null;
      _lastCentroid = null;
      _lastScrollVelocity = Offset.zero;
      _lastScrollTime = null;
      _multiStartCentroid = null;

      // Tap-then-down within 250ms begins tap-and-drag.
      if (settings.tap &&
          _lastSingleTapUp != null &&
          (t - _lastSingleTapUp!) <= _doubleTapDragWindow) {
        _lastSingleTapUp = null;
        _mode = _Mode.dragging;
        _leftHeld = true;
        _send(const ButtonInput(MouseButton.left, down: true));
      } else {
        _mode = _Mode.pointer;
      }
      return;
    }

    if (active.length > _peakActiveFingers) {
      _peakActiveFingers = active.length;
    }

    if (active.length == 2 && _mode != _Mode.dragging) {
      final d = (active[0].current - active[1].current).distance;
      _initialPinchDist = d;
      _lastPinchDist = d;
      _lastCentroid = (active[0].current + active[1].current) / 2.0;
      _lastScrollTime = t;
      _lastScrollVelocity = Offset.zero;
    } else if (active.length >= 3 && _mode != _Mode.dragging) {
      _mode = _Mode.multiSwipe;
      _multiStartCentroid = _centroid(active);
      _multiTriggered = false;
    }
  }

  void move(int id, Offset p, Duration t) {
    final f = _fingers[id];
    if (f == null) return;
    final delta = p - f.current;
    final dtSec = ((t - f.lastTime).inMicroseconds / 1e6).clamp(1e-4, 1.0);
    f.current = p;
    f.lastTime = t;
    final distFromStart = (p - f.start).distance;
    if (distFromStart > f.maxTravel) {
      f.maxTravel = distFromStart;
    }

    final active = _activeFingers;
    if (active.length > _peakActiveFingers) {
      _peakActiveFingers = active.length;
    }

    if (active.length == 1) {
      if (active.first.id != id) return;
      if (_mode == _Mode.idle) _mode = _Mode.pointer;
      if (_mode == _Mode.pointer || _mode == _Mode.dragging) {
        if (delta == Offset.zero) return;
        final speed = delta.distance / dtSec;
        final gain = speedMultiplier(speed);
        _send(MoveInput(delta.dx * gain, delta.dy * gain));
      }
      return;
    }

    if (active.length == 2 && _mode != _Mode.dragging) {
      final d = (active[0].current - active[1].current).distance;
      final centroid = (active[0].current + active[1].current) / 2.0;
      _initialPinchDist ??= d;
      final prevCentroid = _lastCentroid ?? centroid;
      final cDelta = centroid - prevCentroid;
      final pinchDeltaFromStart = (d - _initialPinchDist!).abs();

      if (_mode != _Mode.zoom && pinchDeltaFromStart > _zoomThreshold) {
        _mode = _Mode.zoom;
        final step = d - _lastPinchDist;
        _lastPinchDist = d;
        _lastCentroid = centroid;
        if (step.abs() > 0.1) {
          _send(ZoomInput(step / 100.0));
        }
        return;
      }

      if (_mode == _Mode.zoom) {
        final step = d - _lastPinchDist;
        _lastPinchDist = d;
        _lastCentroid = centroid;
        if (step.abs() > 0.1) {
          _send(ZoomInput(step / 100.0));
        }
        return;
      }

      if (cDelta.distance > 0.5) {
        _mode = _Mode.scroll;
        final sign = settings.natural ? 1.0 : -1.0;
        final sx = cDelta.dx * sign * settings.speed * settings.scroll;
        final sy = cDelta.dy * sign * settings.speed * settings.scroll;
        _send(ScrollInput(sx, sy));
        final scrollDt = _lastScrollTime == null
            ? dtSec
            : ((t - _lastScrollTime!).inMicroseconds / 1e6).clamp(1e-3, 0.5);
        _lastScrollVelocity = Offset(sx / scrollDt, sy / scrollDt);
        _lastScrollTime = t;
      }
      _lastPinchDist = d;
      _lastCentroid = centroid;
      return;
    }

    if (active.length >= 3 && !_multiTriggered && _mode != _Mode.dragging) {
      _mode = _Mode.multiSwipe;
      final start = _multiStartCentroid ??= _centroid(active);
      final cur = _centroid(active);
      final diff = cur - start;
      if (diff.distance >= _multiSwipeThreshold) {
        _multiTriggered = true;
        final bindings = settings.effectiveGestures;
        if (active.length >= 4) {
          _send(ComboInput(bindings.showDesktop));
        } else if (diff.dx.abs() >= diff.dy.abs()) {
          _send(ComboInput(diff.dx > 0 ? bindings.switchNext : bindings.switchPrev));
        } else if (diff.dy < 0) {
          _send(ComboInput(bindings.allWindows));
        }
      }
    }
  }

  void up(int id, Duration t) {
    final removed = _fingers.remove(id);
    if (removed == null) return;

    // Emit scroll glide momentum when releasing a 2-finger scroll.
    if (_mode == _Mode.scroll && _activeFingers.length < 2) {
      _emitGlide();
      _lastScrollVelocity = Offset.zero;
    }

    if (_fingers.isNotEmpty) return;

    if (_mode == _Mode.dragging) {
      if (_leftHeld) {
        _leftHeld = false;
        _send(const ButtonInput(MouseButton.left, down: false));
      }
      _reset();
      return;
    }

    final elapsed = _gestureStart == null ? Duration.zero : (t - _gestureStart!);
    final wasTap =
        settings.tap &&
        elapsed <= _tapMaxDuration &&
        removed.maxTravel < _tapMaxDistance &&
        (_mode == _Mode.pointer || _mode == _Mode.idle);

    if (wasTap) {
      if (_peakActiveFingers >= 2) {
        _send(const ButtonInput(MouseButton.right, down: true));
        _send(const ButtonInput(MouseButton.right, down: false));
        _lastSingleTapUp = null;
      } else {
        _send(const ButtonInput(MouseButton.left, down: true));
        _send(const ButtonInput(MouseButton.left, down: false));
        _lastSingleTapUp = t;
      }
    }

    _reset();
  }

  void cancel() {
    if (_leftHeld) {
      _leftHeld = false;
      _send(const ButtonInput(MouseButton.left, down: false));
    }
    _fingers.clear();
    _lastSingleTapUp = null;
    _reset();
  }

  void _emitGlide() {
    final speed = _lastScrollVelocity.distance;
    if (speed < 120.0) return;
    // Decaying momentum steps (5 frames at ~16 ms intervals).
    var vx = _lastScrollVelocity.dx * 0.016;
    var vy = _lastScrollVelocity.dy * 0.016;
    for (var i = 0; i < 5; i++) {
      vx *= 0.65;
      vy *= 0.65;
      if (math.sqrt(vx * vx + vy * vy) < 0.4) break;
      _send(ScrollInput(vx, vy));
    }
  }

  void _reset() {
    _mode = _Mode.idle;
    _peakActiveFingers = 0;
    _gestureStart = null;
    _initialPinchDist = null;
    _lastCentroid = null;
    _lastScrollTime = null;
    _lastScrollVelocity = Offset.zero;
    _multiStartCentroid = null;
    _multiTriggered = false;
  }

  static Offset _centroid(List<_Finger> fingers) {
    var sx = 0.0;
    var sy = 0.0;
    for (final f in fingers) {
      sx += f.current.dx;
      sy += f.current.dy;
    }
    return Offset(sx / fingers.length, sy / fingers.length);
  }
}

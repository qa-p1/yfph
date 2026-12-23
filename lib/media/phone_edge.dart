import 'dart:async';
import 'dart:ui' as ui;

import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';

/// The pointer and keyboard of a computer on this phone, after they were pushed over the side of
/// its screen. Android only, and only with the yes that also lets the computer touch this phone.
class PhoneEdge {
  PhoneEdge(this.core, this.system, {this.size = _screen, DateTime Function()? clock})
    : _clock = clock ?? DateTime.now {
    _subs = [
      core.events.listen((e) {
        if (e is ToldEvent && e.topic.startsWith('edge.')) _told(e);
      }),
      core.states.listen((s) {
        final from = _from;
        if (from == null) return;
        if (!s.devices.any((d) => d.id == from && d.link == LinkStatus.connected)) _leave();
      }),
    ];
  }

  final CoreApi core;
  final PhoneSystem system;
  final ui.Size Function() size;
  final DateTime Function() _clock;
  late final List<StreamSubscription<Object?>> _subs;

  /// The computer whose pointer is here.
  String? _from;
  double _x = 0;
  double _y = 0;
  bool _down = false;
  final _mods = <int>{};
  DateTime? _pushed;
  DateTime? _pushLast;

  /// The wheel is a finger that drags.
  Timer? _wheel;
  double _wheelY = 0;
  double _wheelX = 0;

  static ui.Size _screen() {
    final v = ui.PlatformDispatcher.instance.views.first;
    return v.physicalSize / v.devicePixelRatio;
  }

  void dispose() {
    _leave();
    for (final s in _subs) {
      unawaited(s.cancel());
    }
  }

  Future<void> _can(String to) async {
    final can = core.now.me.kind == DeviceKind.android
        ? await system.call<Map<Object?, Object?>>('access')
        : null;
    core.hint('edge.can', {'can': can?['touch'] == true}, to);
  }

  void _told(ToldEvent e) {
    final v = e.v;
    switch (e.topic) {
      case 'edge.ask':
        unawaited(_can(e.from));
      case 'edge.enter':
        _leave();
        _from = e.from;
        _x = v.str('side') == 'left' ? 0.02 : 0.98;
        _y = v.num0('at', 0.5).toDouble().clamp(0, 1);
        unawaited(_can(e.from));
        _show();
      case 'edge.leave' when e.from == _from:
        _leave();
      case 'edge.do' when e.from == _from:
        _do(v);
    }
  }

  void _show() => unawaited(system.call<void>('pointer', {'x': _x, 'y': _y, 'on': true}));

  void _touch(String what, [double? x, double? y]) =>
      unawaited(system.call<bool>('touch', {'do': what, 'x': x ?? _x, 'y': y ?? _y}));

  void _leave() {
    if (_from == null) return;
    _from = null;
    if (_down) _touch('up');
    _down = false;
    _endWheel();
    _mods.clear();
    _pushed = null;
    unawaited(system.call<void>('pointer', {'on': false}));
  }

  void _do(Map<String, Object?> v) {
    final on = v['d'] == true;
    if (v['m'] case [final num dx, final num dy]) {
      _move(dx.toDouble(), dy.toDouble());
    } else if (v['w'] case [final num dx, final num dy]) {
      _scroll(dx.toDouble(), dy.toDouble());
    } else if (v['b'] case final String b) {
      _endWheel();
      switch (b) {
        case 'left':
          _down = on;
          _touch(on ? 'down' : 'up');
        case 'right' when on:
          unawaited(system.call<bool>('key', 'back'));
        case 'middle' when on:
          unawaited(system.call<bool>('key', 'home'));
      }
    } else if (v['k'] case final num k) {
      _key(k.toInt(), on, v['t'] is String ? v['t']! as String : null);
    }
  }

  void _move(double dx, double dy) {
    final s = size();
    final x = _x + dx / s.width;
    _y = (_y + dy / s.height).clamp(0, 1);
    _x = x.clamp(0, 1);
    _show();
    if (_down) return _touch('move');
    final side = x < 0
        ? 'left'
        : x > 1
        ? 'right'
        : null;
    final now = _clock();
    if (side == null) {
      _pushed = null;
      return;
    }
    // The same patience as on a computer.
    if (_pushed == null || now.difference(_pushLast!) > const Duration(milliseconds: 120)) {
      _pushed = now;
    }
    _pushLast = now;
    if (now.difference(_pushed!) < const Duration(milliseconds: 200)) return;
    _pushed = null;
    core.hint('edge.out', {'side': side, 'at': _y}, _from!);
  }

  void _scroll(double dx, double dy) {
    if (_down) return;
    final s = size();
    if (_wheel == null) {
      _wheelX = _x;
      _wheelY = _y;
      _touch('down');
    }
    _wheelX = (_wheelX + dx * 4 / s.width).clamp(0.02, 0.98);
    _wheelY = (_wheelY + dy * 4 / s.height).clamp(0.02, 0.98);
    _touch('move', _wheelX, _wheelY);
    _wheel?.cancel();
    _wheel = Timer(const Duration(milliseconds: 160), _endWheel);
  }

  void _endWheel() {
    if (_wheel == null) return;
    _wheel!.cancel();
    _wheel = null;
    _touch('up', _wheelX, _wheelY);
  }

  static const _named = {
    0x28: 'enter',
    0x58: 'enter',
    0x29: 'back',
    0x2A: 'delete',
    0x4C: 'delete_next',
    0x4F: 'right',
    0x50: 'left',
  };
  static const _withCtrl = {0x04: 'all', 0x06: 'copy', 0x19: 'paste', 0x1B: 'cut'};

  void _key(int code, bool on, String? text) {
    if (code >= 224 && code <= 231) {
      on ? _mods.add(code) : _mods.remove(code);
      return;
    }
    if (!on) return;
    final ctrl = _mods.any(const {224, 227, 228, 231}.contains);
    // AltGr is Ctrl and Alt on Windows, and it writes.
    final writes = text != null && text.isNotEmpty && (!ctrl || _mods.contains(230));
    if (writes) {
      unawaited(system.call<bool>('text', text));
      return;
    }
    final name = ctrl ? _withCtrl[code] : _named[code];
    if (name != null) unawaited(system.call<bool>('key', name));
  }
}

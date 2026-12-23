import 'dart:async';

import 'package:yfph/core/models.dart';

/// A computer only takes touches and keys from a phone that says it is used as a touchpad, keyboard
/// or the like, and shows that. Many pages send a key now and then, so this says it for them with
/// the first one, and takes it back when nothing came for a while.
class InputRoles {
  InputRoles({
    required this.now,
    required this.start,
    required this.stop,
    required this.send,
    this.idle = const Duration(seconds: 30),
  });

  /// The same list as in the engine (`is_input_role`).
  static const all = {
    RoleId.touchpad,
    RoleId.keyboard,
    RoleId.slides,
    RoleId.media,
    RoleId.draw,
    RoleId.remote,
    RoleId.screen,
    RoleId.stream,
    RoleId.access,
  };

  final CoreState Function() now;
  final Future<void> Function(RoleId role) start;
  final Future<void> Function(RoleId role) stop;
  final void Function(InputEvent e) send;
  final Duration idle;

  final _waiting = <InputEvent>[];
  final _held = <Object>{};
  RoleId? _mine;
  bool _starting = false;
  DateTime _last = DateTime.now();
  Timer? _look;

  static RoleId roleFor(InputEvent e) => switch (e) {
    MediaInput() => RoleId.media,
    KeyInput() || ComboInput() || TextInput() => RoleId.keyboard,
    _ => RoleId.touchpad,
  };

  bool get _on {
    final s = now();
    final mine = s.roles[s.me.id] ?? const <RoleId, RoleStatus>{};
    return mine.entries.any((r) => all.contains(r.key) && r.value.run == RoleRun.on);
  }

  void add(InputEvent e) {
    _last = DateTime.now();
    if (e case ButtonInput(:final button, :final down)) _hold(button, down);
    if (e case KeyInput(:final code, :final down)) _hold(code, down);
    if (!_starting && _on) return send(e);
    // A finger that keeps moving while the computer answers must not fill the memory.
    if (_waiting.length < 400) _waiting.add(e);
    if (!_starting) unawaited(_begin(roleFor(e)));
  }

  void _hold(Object what, bool down) => down ? _held.add(what) : _held.remove(what);

  Future<void> _begin(RoleId role) async {
    _starting = true;
    try {
      await start(role);
      // It counts when the computer knows of it.
      for (var i = 0; i < 100 && !_on; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
      if (_on) {
        _mine = role;
        _look ??= Timer.periodic(idle ~/ 3, (_) => _maybeStop());
        _waiting.forEach(send);
      }
    } on AppFailure {
      // Without a computer there is nothing to control. The page says so.
    } finally {
      _waiting.clear();
      _starting = false;
    }
  }

  void _maybeStop() {
    if (_held.isNotEmpty || DateTime.now().difference(_last) < idle) return;
    final role = _mine;
    _mine = null;
    _look?.cancel();
    _look = null;
    if (role != null) unawaited(stop(role).catchError((Object _) {}));
  }

  void dispose() => _look?.cancel();
}

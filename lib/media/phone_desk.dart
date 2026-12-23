import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';

/// What the computer may do with this phone while it shows it: touch it, type, and read and answer
/// notifications. Each of these needs a yes of the person in the settings of Android first.
///
/// Topics: `phone.look`, `phone.settings {page}`, `phone.touch {do, x, y}`, `phone.key {key}`,
/// `phone.text {text}`, `phone.notes {on}`, `note.reply {key, text}`, `note.dismiss {key}`,
/// `note.call {key, do}`. Told by the phone: `note {…}` and `note.gone {key}`.
class PhoneDesk {
  PhoneDesk(this.core, this.system) {
    _subs = [
      core.events.listen((e) {
        if (e is ToldEvent) unawaited(_told(e));
      }),
      system.on('note').listen((n) => _note(n)),
      system.on('note.gone').listen((k) => _tellAll('note.gone', {'key': '$k'})),
      system.on('notes').listen((_) => unawaited(_all())),
      core.states.listen((s) {
        _readers.removeWhere(
          (id) => !s.devices.any((d) => d.id == id && d.link == LinkStatus.connected),
        );
      }),
    ];
  }

  final CoreApi core;
  final PhoneSystem system;
  late final List<StreamSubscription<Object?>> _subs;

  /// The computers with a page open that shows notifications.
  final Set<String> _readers = {};

  /// Icons go over once for each app.
  final Set<(String, String)> _iconSent = {};

  static const none = <String, Object?>{'done': false};

  /// Whether this computer sees the phone right now. Only then it may touch it.
  bool get _shown => core.now.roles[core.now.me.id]?[RoleId.phoneScreen]?.run == RoleRun.on;

  Future<void> _told(ToldEvent e) async {
    final v = e.v;
    String text(String k) => v[k] is String ? v[k]! as String : '';
    void answer(Map<String, Object?> a) {
      if (v['q'] != null) core.hint(e.topic, {...a, 'q': v['q']}, e.from);
    }

    void done(bool? ok) => answer({'done': ok ?? false});

    switch (e.topic) {
      case 'phone.look':
        final can = await system.call<Map<Object?, Object?>>('access');
        answer({
          'touch': can?['touch'] == true,
          'notes': can?['notes'] == true,
          'android': core.now.me.kind == DeviceKind.android,
        });
      case 'phone.settings':
        await system.call<void>('settings', text('page'));
        done(true);
      case 'phone.touch' when _shown:
        done(
          await system.call<bool>('touch', {
            'do': text('do'),
            'x': _num(v['x']),
            'y': _num(v['y']),
          }),
        );
      case 'phone.key' when _shown:
        done(await system.call<bool>('key', text('key')));
      case 'phone.text' when _shown:
        done(await system.call<bool>('text', text('text')));
      case 'phone.notes':
        if (v['on'] == true) {
          _readers.add(e.from);
          _iconSent.removeWhere((i) => i.$1 == e.from);
          await _all();
        } else {
          _readers.remove(e.from);
        }
      case 'note.reply':
        done(await system.call<bool>('note.reply', {'key': text('key'), 'text': text('text')}));
      case 'note.dismiss':
        done(await system.call<bool>('note.dismiss', text('key')));
      case 'note.call':
        done(await system.call<bool>('call.do', {'key': text('key'), 'do': text('do')}));
      case 'phone.touch' || 'phone.key' || 'phone.text':
        answer(none);
    }
  }

  static double _num(Object? v) => v is num ? v.toDouble() : 0;

  void _tellAll(String topic, Map<String, Object?> v) {
    for (final to in _readers) {
      core.hint(topic, v, to);
    }
  }

  Future<void> _all() async {
    if (_readers.isEmpty) return;
    final all = await system.call<List<Object?>>('notes') ?? const <Object?>[];
    all.forEach(_note);
  }

  /// Apps whose notifications stay on the phone.
  Set<String> get _off => switch (core.now.settings['notes.off']) {
    final List<Object?> l => {for (final a in l) '$a'},
    _ => const {},
  };

  void _note(Object? raw) {
    if (raw is! Map) return;
    final n = {for (final e in raw.entries) '${e.key}': e.value};
    final app = '${n['id']}';
    if (_off.contains(app)) return;
    final icon = n.remove('icon');
    for (final to in _readers) {
      final first = icon is Uint8List && _iconSent.add((to, app));
      core.hint('note', {...n, if (first) 'icon': base64Encode(icon)}, to);
    }
  }

  void dispose() {
    for (final s in _subs) {
      unawaited(s.cancel());
    }
  }
}

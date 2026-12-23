import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';

/// One notification of a phone.
@immutable
class Note {
  const Note({
    required this.key,
    required this.app,
    required this.appId,
    required this.title,
    required this.text,
    required this.time,
    this.canReply = false,
    this.call,
    this.lines = const [],
  });

  factory Note.fromMap(Map<String, Object?> v) => Note(
    key: v.str('key'),
    app: v.str('app'),
    appId: v.str('id'),
    title: v.str('title'),
    text: v.str('text'),
    time: v.num0('time').toInt(),
    canReply: v.yes('reply'),
    call: v['call'] as String?,
    lines: [for (final l in v.maps('lines')) (text: l.str('text'), mine: l.str('who').isEmpty)],
  );

  final String key;
  final String app;
  final String appId;
  final String title;
  final String text;
  final int time;
  final bool canReply;

  /// `ringing` or `active`.
  final String? call;

  /// What was said before, oldest first.
  final List<({String text, bool mine})> lines;

  /// The whole talk: a notification without earlier lines is one line itself.
  List<({String text, bool mine})> get talk =>
      lines.isNotEmpty ? lines : [if (text.isNotEmpty) (text: text, mine: false)];
}

/// What the phone lets this computer do.
@immutable
class PhoneAccess {
  const PhoneAccess({required this.touch, required this.notes});
  final bool touch;
  final bool notes;
}

/// The notifications of one phone while a page shows them. Nothing is kept afterwards.
class PhoneNotes extends ChangeNotifier {
  PhoneNotes(this.core, this.phone) {
    _subs = [
      core.told('note').where((e) => e.from == phone).listen((e) => _put(e.v)),
      core.told('note.gone').where((e) => e.from == phone).listen((e) {
        _notes.remove(e.v.str('key'));
        notifyListeners();
      }),
    ];
    core.hint('phone.notes', const {'on': true}, phone);
    unawaited(look());
    // The person may allow something on the phone meanwhile.
    _again = Timer.periodic(const Duration(seconds: 3), (_) {
      if (access case PhoneAccess(touch: true, notes: true)) return;
      unawaited(look());
    });
  }

  final CoreApi core;
  final String phone;
  late final List<StreamSubscription<Object?>> _subs;
  late final Timer _again;
  bool _gone = false;

  final _notes = <String, Note>{};
  final _icons = <String, Uint8List>{};

  /// What was written here and is not in the notification yet.
  final _said = <String, List<String>>{};

  PhoneAccess? access;

  Future<void> look() async {
    try {
      final v = await core.ask('phone.look', const {}, phone);
      if (_gone) return;
      final before = access?.notes;
      access = PhoneAccess(touch: v.yes('touch'), notes: v.yes('notes'));
      if (before == false && access!.notes) {
        core.hint('phone.notes', const {'on': true}, phone);
      }
      notifyListeners();
    } on AppFailure {
      // The phone is busy or gone. The page says so by itself.
    }
  }

  void _put(Map<String, Object?> v) {
    final n = Note.fromMap(v);
    if (n.key.isEmpty) return;
    if (v['icon'] case final String b64) {
      try {
        _icons[n.appId] = base64Decode(b64);
      } on FormatException {
        // The page has its own picture for that.
      }
    }
    final said = _said[n.key];
    if (said != null) {
      final there = {for (final l in n.lines) l.text};
      said.removeWhere(there.contains);
    }
    _notes[n.key] = n;
    notifyListeners();
  }

  /// Newest first, without calls.
  List<Note> get notes =>
      _notes.values.where((n) => n.call == null).toList()..sort((a, b) => b.time.compareTo(a.time));

  Note? get call => _notes.values.where((n) => n.call != null).firstOrNull;

  Note? of(String key) => _notes[key];

  Uint8List? icon(String appId) => _icons[appId];

  List<({String text, bool mine})> talk(Note n) => [
    ...n.talk,
    for (final t in _said[n.key] ?? const <String>[]) (text: t, mine: true),
  ];

  static const _late = AppFailure(
    FailureCode.notFound,
    'This notification is gone. Open the app on your phone.',
  );

  Future<void> _do(String topic, Map<String, Object?> v) async {
    final got = await core.ask(topic, v, phone);
    if (!got.yes('done')) throw _late;
  }

  Future<void> reply(Note n, String text) async {
    await _do('note.reply', {'key': n.key, 'text': text});
    if (_gone) return;
    (_said[n.key] ??= []).add(text);
    notifyListeners();
  }

  Future<void> dismiss(Note n) async {
    _notes.remove(n.key);
    notifyListeners();
    await _do('note.dismiss', {'key': n.key});
  }

  Future<void> answer(Note n, {required bool yes}) =>
      _do('note.call', {'key': n.key, 'do': yes ? 'answer' : 'end'});

  @override
  void dispose() {
    _gone = true;
    _again.cancel();
    for (final s in _subs) {
      unawaited(s.cancel());
    }
    core.hint('phone.notes', const {'on': false}, phone);
    super.dispose();
  }
}

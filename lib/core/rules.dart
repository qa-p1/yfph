import 'package:flutter/foundation.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';

/// An automation: when this happens, do that. The computer keeps and runs them.
@immutable
class Rule {
  const Rule({
    required this.id,
    this.on = true,
    this.when = const {},
    this.only = const [],
    this.then = const [],
    this.undo = false,
    this.scripts = false,
    this.preset = '',
  });

  factory Rule.fromJson(Map<String, Object?> j) => Rule(
    id: j.str('id'),
    on: j.yes('on', or: true),
    when: {...?j['when'] as Map<String, Object?>?},
    only: j.maps('only'),
    then: [for (final s in j.maps('then')) DeckStep.fromJson(s)],
    undo: j.yes('undo'),
    scripts: j.yes('scripts'),
    preset: j.str('preset'),
  );

  final String id;
  final bool on;

  /// What starts it: `kind` and what that needs. Empty for one that is still made.
  final Map<String, Object?> when;

  /// It runs only while all of these are so.
  final List<Map<String, Object?>> only;
  final List<DeckStep> then;

  /// Takes it back when it is over.
  final bool undo;

  /// Scripts may run. Only the computer can allow it.
  final bool scripts;

  /// The preset that it was made with.
  final String preset;

  bool get hasScript => then.any((s) => s.kind == 'script');

  /// Whether what starts it also ends, like an app that closes.
  bool get ends => const {'app', 'game', 'device', 'battery', 'in_use'}.contains(when['kind']);

  Rule copyWith({
    bool? on,
    Map<String, Object?>? when,
    List<Map<String, Object?>>? only,
    List<DeckStep>? then,
    bool? undo,
    bool? scripts,
  }) => Rule(
    id: id,
    on: on ?? this.on,
    when: when ?? this.when,
    only: only ?? this.only,
    then: then ?? this.then,
    undo: undo ?? this.undo,
    scripts: scripts ?? this.scripts,
    preset: preset,
  );

  /// [name] is the rule in words, for the list of what ran.
  Map<String, Object?> toJson(String name) => {
    'id': id,
    'name': name,
    'on': on,
    'when': when.isEmpty ? {'kind': 'never'} : when,
    'only': only,
    'then': [for (final s in then) s.toJson()],
    'undo': undo && ends,
    'scripts': scripts,
    if (preset.isNotEmpty) 'preset': preset,
  };
}

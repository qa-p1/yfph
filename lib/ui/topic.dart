import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';

/// The computer this phone talks to, or this computer itself, when it can be reached.
final reachableProvider = Provider<String?>((ref) {
  final core = ref.watch(coreProvider);
  final s = ref.watch(stateProvider).value ?? core.now;
  if (s.me.kind.isComputer) return s.me.id;
  final pc = s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
  return pc?.link == LinkStatus.connected ? pc!.id : null;
});

/// What the computer tells about one topic, for as long as a page that shows it is open.
///
/// Null until the first news. It asks again when the connection comes back.
final topicProvider = NotifierProvider.autoDispose
    .family<TopicNotifier, Map<String, Object?>?, String>(TopicNotifier.new);

class TopicNotifier extends Notifier<Map<String, Object?>?> {
  TopicNotifier(this.topic);

  final String topic;

  @override
  Map<String, Object?>? build() {
    final core = ref.watch(coreProvider);
    if (ref.watch(reachableProvider) == null) return null;
    final sub = core.told(topic).listen((e) {
      if (!e.v.containsKey('q')) state = e.v;
    });
    // Asked after this first build, because made-up devices answer at once.
    scheduleMicrotask(() => core.hint(topic, {'on': true}));
    ref.onDispose(() {
      unawaited(sub.cancel());
      core.hint(topic, {'on': false});
    });
    return null;
  }

  /// Shows a change at once, before the computer confirms it.
  void show(Map<String, Object?> patch) => state = {...?state, ...patch};
}

extension JsonReads on Map<String, Object?> {
  String str(String k, [String or = '']) => switch (this[k]) {
    final String s => s,
    _ => or,
  };
  double num0(String k, [double or = 0]) => switch (this[k]) {
    final num n => n.toDouble(),
    _ => or,
  };
  bool yes(String k, {bool or = false}) => switch (this[k]) {
    final bool b => b,
    _ => or,
  };
  List<Map<String, Object?>> maps(String k) => [
    if (this[k] case final List<Object?> l)
      for (final e in l)
        if (e is Map) {for (final x in e.entries) '${x.key}': x.value},
  ];
}

/// Sends a file to the computer in parts and gives back the name to take it by.
Future<String> sendFile(
  CoreApi core,
  Uint8List bytes, {
  String to = '',
  void Function(double done)? onDone,
}) async {
  const part = 48 * 1024;
  final id = 'up${DateTime.now().microsecondsSinceEpoch}';
  for (var at = 0; at < bytes.length || at == 0; at += part) {
    final end = (at + part).clamp(0, bytes.length);
    await core.ask('file.part', {
      'id': id,
      'first': at == 0,
      'b64': base64Encode(Uint8List.sublistView(bytes, at, end)),
    }, to);
    onDone?.call(bytes.isEmpty ? 1 : end / bytes.length);
  }
  return id;
}

/// Puts files together that arrive in parts from the computer.
class FileParts {
  final _parts = BytesBuilder(copy: false);

  /// The whole file, once its last part is here.
  Uint8List? add(Map<String, Object?> v) {
    if (v['first'] == true) _parts.clear();
    if (v['b64'] case final String s) _parts.add(base64Decode(s));
    return v['last'] == true ? _parts.takeBytes() : null;
  }
}

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';

export 'package:yfph/core/talk.dart' show JsonReads;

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

/// Sends a file to the computer in parts and gives back the name to take it by.
Future<String> sendFile(
  CoreApi core,
  Uint8List bytes, {
  String to = '',
  void Function(double done)? onDone,
}) => sendStream(core, Stream.value(bytes), bytes.length, to: to, onDone: onDone);

/// The same for a film that would not fit in the memory. [goOn] is asked before every part, and
/// ends it with [Stopped] when it says no.
Future<String> sendStream(
  CoreApi core,
  Stream<List<int>> data,
  int size, {
  String to = '',
  void Function(double done)? onDone,
  bool Function()? goOn,
}) async {
  const part = 48 * 1024;
  // Several on their way at once, so that a far router does not make it slow.
  const many = 8;
  final id = 'up${DateTime.now().microsecondsSinceEpoch}';
  final waiting = <Future<void>>[];
  var at = 0;
  Future<void> send(Uint8List piece) async {
    if (goOn?.call() == false) throw const Stopped();
    final here = at;
    at += piece.length;
    waiting.add(
      core
          .ask('file.part', {'id': id, 'at': here, 'b64': base64Encode(piece)}, to)
          .then((_) => onDone?.call(size == 0 ? 1 : ((here + piece.length) / size).clamp(0, 1))),
    );
    if (waiting.length >= many) await waiting.removeAt(0);
  }

  final rest = BytesBuilder(copy: false);
  try {
    await for (final chunk in data) {
      rest.add(chunk);
      if (rest.length < part) continue;
      final all = rest.takeBytes();
      var from = 0;
      for (; all.length - from >= part; from += part) {
        await send(Uint8List.sublistView(all, from, from + part));
      }
      if (from < all.length) rest.add(Uint8List.sublistView(all, from));
    }
    if (rest.isNotEmpty || at == 0) await send(rest.takeBytes());
    await Future.wait(waiting);
  } catch (_) {
    // The others fail the same way, and nobody waits for them any more.
    for (final w in waiting) {
      unawaited(w.catchError((Object _) {}));
    }
    rethrow;
  }
  return id;
}

/// The person changed their mind.
class Stopped implements Exception {
  const Stopped();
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

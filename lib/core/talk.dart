import 'dart:async';

import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// Talking to one feature on the other side, like `stats` or `photos`.
///
/// On a phone the other side is the active computer. On a computer it is the engine, or a phone when
/// `to` names one.
extension Talk on CoreApi {
  Future<void> tell(String topic, [Map<String, Object?> v = const {}, String to = '']) =>
      run(Tell(topic, v, to: to));

  /// Like [tell] for things that repeat, where one that gets lost does not matter.
  void hint(String topic, [Map<String, Object?> v = const {}, String to = '']) =>
      unawaited(tell(topic, v, to).catchError((Object _) {}));

  Stream<ToldEvent> told(String topic) =>
      events.where((e) => e is ToldEvent && e.topic == topic).cast<ToldEvent>();

  /// Asks and waits for the answer. Throws [AppFailure] when the other side cannot do it.
  Future<Map<String, Object?>> ask(
    String topic, [
    Map<String, Object?> v = const {},
    String to = '',
    Duration wait = const Duration(seconds: 10),
  ]) async {
    final q = _next++;
    final answer = Completer<Map<String, Object?>>();
    final heard = told(topic).listen((e) {
      if (e.v['q'] == q && !answer.isCompleted) answer.complete(e.v);
    });
    final Map<String, Object?> got;
    try {
      await tell(topic, {...v, 'q': q}, to);
      got = await answer.future.timeout(wait, onTimeout: () => throw _late);
    } finally {
      unawaited(heard.cancel());
    }
    final error = got['error'];
    if (error is Map) {
      throw AppFailure.fromJson({for (final e in error.entries) '${e.key}': e.value});
    }
    return got;
  }
}

var _next = DateTime.now().millisecondsSinceEpoch % 1000000000;

AppFailure get _late => AppFailure.fromCode(FailureCode.linkLost);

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
  Map<String, Object?>? inner(String k) => switch (this[k]) {
    final Map<Object?, Object?> m => {for (final x in m.entries) '${x.key}': x.value},
    _ => null,
  };
  List<String> strings(String k) => [
    if (this[k] case final List<Object?> l)
      for (final e in l)
        if (e is String) e,
  ];
  List<Map<String, Object?>> maps(String k) => [
    if (this[k] case final List<Object?> l)
      for (final e in l)
        if (e is Map) {for (final x in e.entries) '${x.key}': x.value},
  ];
}

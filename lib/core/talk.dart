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
    final answer = told(topic)
        .firstWhere((e) => e.v['q'] == q)
        .timeout(wait, onTimeout: () => throw _late);
    // Nobody may listen any more when the command itself fails.
    answer.ignore();
    await tell(topic, {...v, 'q': q}, to);
    final got = await answer;
    final error = got.v['error'];
    if (error is Map) {
      throw AppFailure.fromJson({for (final e in error.entries) '${e.key}': e.value});
    }
    return got.v;
  }
}

var _next = DateTime.now().millisecondsSinceEpoch % 1000000000;

AppFailure get _late => AppFailure.fromCode(FailureCode.linkLost);

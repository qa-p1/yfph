import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/voices.dart';
import 'package:yfph/ui/kept.dart';
import 'package:yfph/ui/topic.dart';

/// What the plugins of the computer bring. The phone remembers it, so that it is there at once.
final broughtProvider = Provider<Map<String, Object?>>(
  (ref) => switch (ref.watch(keptProvider.select((s) => s['brought']))) {
    final Map<String, Object?> m => m,
    _ => const {},
  },
);

/// The voices of yfph and those of plugins.
final allVoicesProvider = Provider<List<Voice>>(
  (ref) => [
    ...ref.watch(voicesProvider).value ?? const <Voice>[],
    ...ref.watch(broughtProvider).maps('voices'),
  ],
);

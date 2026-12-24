import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/pad/layout.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/brought.dart';
import 'package:yfph/ui/kept.dart';

/// The layouts that come with yfph, in the order they are shown.
const builtInLayouts = ['gamepad', 'wheel', 'flight', 'arcade', 'dance', 'one_hand'];

final _assetsProvider = FutureProvider<List<PadLayout>>(
  (ref) async => [
    for (final id in builtInLayouts)
      PadLayout.fromJson(
        jsonDecode(await rootBundle.loadString('assets/layouts/$id.json')) as Map<String, Object?>,
      ),
  ],
);

/// Every layout: the built-in ones, changed or not, and the person's own.
final layoutsProvider = Provider<List<PadLayout>>((ref) {
  final built = [
    ...ref.watch(_assetsProvider).value ?? const <PadLayout>[],
    for (final j in ref.watch(broughtProvider).maps('layouts')) ?_read(j),
  ];
  final mine = [
    for (final j in ref.watch(keptProvider)['pad.layouts'] as List<Object?>? ?? const [])
      if (j is Map) ?_read(j.cast<String, Object?>()),
  ];
  return [
    for (final b in built) mine.where((m) => m.id == b.id).firstOrNull ?? b,
    for (final m in mine)
      if (!built.any((b) => b.id == m.id)) m,
  ];
});

PadLayout? _read(Map<String, Object?> j) {
  try {
    return PadLayout.fromJson(j);
  } on FormatException {
    return null;
  }
}

extension LayoutsStore on WidgetRef {
  List<Map<String, Object?>> _mine() => [
    for (final j in read(keptProvider)['pad.layouts'] as List<Object?>? ?? const [])
      if (j is Map) j.cast<String, Object?>(),
  ];

  bool isChanged(String id) => _mine().any((j) => j['id'] == id);

  void saveLayout(PadLayout l) => keep('pad.layouts', [
    for (final j in _mine())
      if (j['id'] != l.id) j,
    l.toJson(),
  ]);

  /// Deletes a layout of one's own. A built-in one goes back to how it came.
  void dropLayout(String id) => keep('pad.layouts', [
    for (final j in _mine())
      if (j['id'] != id) j,
  ]);
}

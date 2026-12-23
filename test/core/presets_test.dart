import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/preset_parts.dart';

void main() {
  test('C4/C5 bundled JSON assets (shortcuts, deck, presets) parse cleanly', () {
    final shortcuts = jsonDecode(File('assets/shortcuts.json').readAsStringSync()) as Map;
    final apps = shortcuts['apps'] as List;
    expect(apps.length, 20);
    for (final a in apps.cast<Map>()) {
      expect((a['doc_url'] as String).startsWith('https://'), isTrue);
    }

    final deck = Deck.fromJson(
      (jsonDecode(File('assets/deck.json').readAsStringSync()) as Map).cast<String, Object?>(),
    );
    expect(deck.pages.length, greaterThanOrEqualTo(2));

    final presetsRaw = jsonDecode(File('assets/presets.json').readAsStringSync()) as List;
    final presets = [
      for (final p in presetsRaw) Preset.fromJson((p as Map).cast<String, Object?>()),
    ];
    expect(presets.length, 8);
    for (final p in presets) {
      expect(presetPage(p), isNotNull, reason: p.id);
    }
    expect(presetPage(presets.first), '/meeting');
  });
}

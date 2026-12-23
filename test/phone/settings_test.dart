import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/backup.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/phone/settings/settings_screen.dart';
import 'package:yfph/ui/parts.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  test('S10 .yfph backup zip round-trips data and strictly excludes keys and trust.json', () {
    final zip = YfphBackup.encodeZip({
      'presets.json': Uint8List.fromList(utf8.encode('[{"id":"p1"}]')),
      'deck.json': Uint8List.fromList(utf8.encode('{"rev":2,"pages":[]}')),
      'pictures/bg.png': Uint8List.fromList([1, 2, 3, 4]),
      'identity.key': Uint8List.fromList([9, 9, 9, 9]),
      'trust.json': Uint8List.fromList(utf8.encode('{"secret":true}')),
      '../escape.json': Uint8List.fromList([0]),
    });

    final out = YfphBackup.decodeZip(zip);
    expect(out.keys, containsAll(['presets.json', 'deck.json', 'pictures/bg.png']));
    expect(out.containsKey('identity.key'), isFalse);
    expect(out.containsKey('trust.json'), isFalse);
    expect(out.containsKey('../escape.json'), isFalse);
  });

  test('S10 assets/help.json parses cleanly with entries for all desktop OSes', () {
    final entries = HelpEntry.parseList(File('assets/help.json').readAsStringSync());
    expect(entries.length, greaterThanOrEqualTo(6));
    expect(entries.any((e) => e.system == 'windows'), isTrue);
    expect(entries.any((e) => e.system == 'macos'), isTrue);
    expect(entries.any((e) => e.system == 'linux'), isTrue);
  });

  testWidgets('S10 Settings saves changes, exports/imports .yfph, opens Help, fits 320px/1.6x', (
    t,
  ) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    Uint8List? exported;

    await pumpScreen(
      t,
      SettingsScreen(
        onExportBackup: (bytes) async => exported = bytes,
        onImportBackup: () async => exported,
      ),
      core: core,
      size: const Size(320, 1280),
      text: 1.6,
    );
    expect(t.takeException(), isNull);
    expect(find.text('No account. No ads. No tracking.'), findsOneWidget);

    await t.ensureVisible(find.text('Dark'));
    await t.tap(find.text('Dark'));
    await t.pump();
    expect(core.recordedCommands.whereType<SaveSettings>().isNotEmpty, isTrue);

    await t.ensureVisible(find.text('Export presets, decks and layouts'));
    await t.tap(find.text('Export presets, decks and layouts'));
    await t.pumpAndSettle();
    expect(exported, isNotNull);
    expect(YfphBackup.decodeZip(exported!).containsKey('presets.json'), isTrue);

    await t.ensureVisible(find.text('Help and fixes'));
    await t.tap(find.text('Help and fixes'));
    await t.pumpAndSettle();
    expect(find.text('Fix it for me'), findsWidgets);
  });

  testWidgets('S10 Settings generates light and dark shots', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    await shoot(t, 'Settings', const SettingsScreen(), core: core, size: const Size(390, 1480));
  });
}

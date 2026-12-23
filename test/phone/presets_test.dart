import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/shortcuts.dart';
import 'package:yfph/phone/presets/meeting_screen.dart';
import 'package:yfph/phone/presets/presets_screen.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/preset_edit.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([CoreState? s]) => FakeCore(start: s ?? FakeCore.connected(), delay: Duration.zero);

Iterable<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((t) => t.topic == topic);

final _book = [
  shortcutBookProvider.overrideWith(
    (_) => ShortcutBook.parse(File('assets/shortcuts.json').readAsStringSync()),
  ),
];

void main() {
  testWidgets('a preset is copied and ended from its menu', (t) async {
    final core = _core();
    await pumpScreen(t, const PresetsScreen(), core: core, size: const Size(390, 1200));
    await t.longPress(find.text('Meeting'));
    await t.pumpAndSettle();
    await t.tap(find.text('Copy'));
    await t.pumpAndSettle();
    final all = core.recordedCommands.whereType<SavePresets>().last.list;
    expect((all.last.name, all.last.builtIn), ('Meeting 2', false));
    await t.longPress(find.text('Meeting'));
    await t.pumpAndSettle();
    await t.tap(find.text('End it'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<StopPreset>().length, 1);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a new preset has a name, roles with settings, and what starts it', (t) async {
    final core = _core();
    await pumpScreen(
      t,
      const PresetEditScreen(presetId: 'new'),
      core: core,
      size: const Size(390, 1200),
    );
    await t.pump();
    await t.enterText(find.byType(TextField), 'Late');
    await t.tap(find.text('Webcam'));
    await t.pumpAndSettle();
    await t.tap(find.text('Back'));
    await t.pump();
    await t.tap(find.text('Blurred'));
    await t.pump();
    await t.tap(find.text('Done'));
    await t.pumpAndSettle();
    expect(find.text('Back camera, blurred room'), findsOneWidget);
    // The mic is switched off, so it is not part of it.
    await t.tap(find.byType(YfSwitch).at(1));
    await t.pump();
    await t.tap(find.textContaining('An app opens'));
    await t.pumpAndSettle();
    await t.tap(find.text('Firefox'));
    await t.pumpAndSettle();
    expect(find.textContaining('Firefox opens'), findsOneWidget);
    await t.tap(find.text('Save preset'));
    await t.pump();
    await t.pump();
    final p = core.recordedCommands.whereType<SavePresets>().last.list.last;
    expect(p.name, 'Late');
    expect([for (final r in p.roles) r.role], [RoleId.camera]);
    expect(p.roles.single.settings, {'lens': 'back', 'background': 'blur'});
    final rule = _told(core, 'auto.put').single.v['rule']! as Map;
    expect((rule['preset'], rule['undo']), (p.id, true));
    expect(rule['when'], {'kind': 'app', 'name': 'Firefox', 'open': true});
    expect(((rule['then'] as List).single as Map)['args'], {
      'do': 'preset',
      'id': p.id,
      'name': 'Late',
    });
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the call buttons send the keys of the call app', (t) async {
    final core = _core();
    await pumpScreen(
      t,
      const MeetingScreen(),
      core: core,
      size: const Size(320, 1080),
      text: 1.6,
      overrides: _book,
    );
    await t.pump();
    expect(t.takeException(), isNull);
    await t.ensureVisible(find.text('Raise hand'));
    await t.tap(find.text('Raise hand'));
    await t.pump();
    expect((core.recordedInputs.last as ComboInput).codes, [226, 28]);
    await t.pumpWidget(const SizedBox());

    final other = FakeCore.connected();
    await pumpScreen(
      t,
      const MeetingScreen(),
      core: _core(
        other.copyWith(
          computer: const ComputerInfo(frontApp: 'gimp', frontAppName: 'GIMP'),
        ),
      ),
      overrides: _book,
    );
    await t.pump();
    expect(find.text('Raise hand'), findsNothing);
    expect(find.text('Leave call'), findsNothing);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('all three look like their pictures and fit small screens', (t) async {
    await shoot(t, 'Presets', const PresetsScreen(), core: _core(), size: const Size(390, 1000));
    await t.pumpWidget(const SizedBox());
    await shoot(
      t,
      'PresetEdit',
      const PresetEditScreen(presetId: 'streaming'),
      core: _core(),
      size: const Size(390, 960),
    );
    await t.pumpWidget(const SizedBox());
    await shoot(
      t,
      'Meeting',
      const MeetingScreen(),
      core: _core(),
      size: const Size(390, 860),
      darkOnly: true,
      overrides: _book,
    );
    await t.pumpWidget(const SizedBox());
    for (final page in const [PresetsScreen(), PresetEditScreen(presetId: 'new')]) {
      await pumpScreen(t, page, core: _core(), size: const Size(320, 1080), text: 1.6);
      await t.pump();
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    }
  });
}

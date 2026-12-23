import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/presets/meeting_screen.dart';
import 'package:yfph/phone/presets/preset_edit_screen.dart';
import 'package:yfph/phone/presets/presets_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets('S9 Presets starts presets and fits 320px/1.6x', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const PresetsScreen(), core: core, size: const Size(320, 1080), text: 1.6);
    expect(t.takeException(), isNull);
    expect(find.text('Gaming'), findsOneWidget);

    await t.ensureVisible(find.text('Gaming'));
    await t.tap(find.text('Gaming'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<StartPreset>().any((c) => c.id == 'gaming'), isTrue);
  });

  testWidgets('S9 PresetEdit saves edited preset and fits 320px/1.6x', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(
      t,
      const PresetEditScreen(presetId: 'new'),
      core: core,
      size: const Size(320, 1080),
      text: 1.6,
    );
    expect(t.takeException(), isNull);
    await t.tap(find.text('Save preset'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<SavePresets>().length, 1);
  });

  testWidgets('S9 Meeting hides Raise hand & Leave call when call app is unknown', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    await pumpScreen(t, const MeetingScreen(), core: core, size: const Size(320, 1080), text: 1.6);
    expect(t.takeException(), isNull);
    expect(find.text('Raise hand'), findsOneWidget);
    expect(find.text('Leave call'), findsOneWidget);

    // Unknown call app hides Raise hand / Leave call
    final noAppState = FakeCore.connected().copyWith(
      computer: const ComputerInfo(volume: 0.7, muted: false),
    );
    final noAppCore = FakeCore(start: noAppState, delay: Duration.zero);
    addTearDown(noAppCore.dispose);
    await pumpScreen(t, const MeetingScreen(), core: noAppCore);
    expect(find.text('Raise hand'), findsNothing);
    expect(find.text('Leave call'), findsNothing);
  });

  testWidgets('S9 Presets, PresetEdit, and Meeting generate shots', (t) async {
    final core1 = FakeCore(delay: Duration.zero);
    addTearDown(core1.dispose);
    await shoot(t, 'Presets', const PresetsScreen(), core: core1, size: const Size(390, 960));

    final core2 = FakeCore(delay: Duration.zero);
    addTearDown(core2.dispose);
    await shoot(
      t,
      'PresetEdit',
      const PresetEditScreen(presetId: 'new'),
      core: core2,
      size: const Size(390, 1140),
    );

    final core3 = FakeCore(delay: Duration.zero);
    addTearDown(core3.dispose);
    await shoot(
      t,
      'Meeting',
      const MeetingScreen(),
      core: core3,
      size: const Size(390, 1040),
      darkOnly: true,
    );
  });
}

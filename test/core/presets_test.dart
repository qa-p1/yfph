import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/presets.dart';

class _RefusingCameraCore extends FakeCore {
  _RefusingCameraCore({super.start}) : super(delay: Duration.zero);

  @override
  Future<void> run(Command c) async {
    if (c is StartRole && c.role == RoleId.camera) {
      throw AppFailure.fromCode(FailureCode.noPermission);
    }
    return super.run(c);
  }
}

void main() {
  test('C5 PresetRunner keeps mic running when camera is refused during Meeting', () async {
    final core = _RefusingCameraCore(start: FakeCore.empty());
    addTearDown(core.dispose);

    final runner = PresetRunner(core);
    const meeting = Preset(
      id: 'meeting',
      name: 'Meeting',
      icon: 'videoCamera',
      color: 'cobalt',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.camera),
        PresetRole(role: RoleId.mic),
      ],
    );

    final res = await runner.start(meeting);
    expect(res.failures[RoleId.camera]?.code, FailureCode.noPermission);
    expect(res.started, [RoleId.mic]);
    expect(core.now.roles[core.now.me.id]?[RoleId.mic]?.run, RoleRun.on);
  });

  test('C5 stopping a preset leaves touchpad on if it was already on before', () async {
    final core = FakeCore(start: FakeCore.empty(), delay: Duration.zero);
    addTearDown(core.dispose);

    // Touchpad was already on before starting Meeting.
    await core.run(StartRole(core.now.me.id, RoleId.touchpad));
    expect(core.now.roles[core.now.me.id]?[RoleId.touchpad]?.run, RoleRun.on);

    final runner = PresetRunner(core);
    const meeting = Preset(
      id: 'meeting',
      name: 'Meeting',
      icon: 'videoCamera',
      color: 'cobalt',
      builtIn: true,
      roles: [
        PresetRole(role: RoleId.camera),
        PresetRole(role: RoleId.mic),
      ],
    );
    await runner.start(meeting);
    expect(core.now.roles[core.now.me.id]?[RoleId.camera]?.run, RoleRun.on);
    expect(core.now.roles[core.now.me.id]?[RoleId.mic]?.run, RoleRun.on);

    await runner.stop();
    expect(core.now.roles[core.now.me.id]?[RoleId.camera]?.run, RoleRun.off);
    expect(core.now.roles[core.now.me.id]?[RoleId.mic]?.run, RoleRun.off);
    expect(core.now.roles[core.now.me.id]?[RoleId.touchpad]?.run, RoleRun.on);
  });

  test('C4/C5 bundled JSON assets (shortcuts, deck, presets) parse cleanly', () {
    final shortcuts = jsonDecode(File('assets/shortcuts.json').readAsStringSync()) as Map;
    final apps = shortcuts['apps'] as List;
    expect(apps.length, 16);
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
    expect(presets.length, 6);
  });
}

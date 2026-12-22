import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';

void main() {
  test('StopAll turns every role off and clears runningPreset', () async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    expect(core.now.anyRoleLive, isTrue);
    expect(core.now.runningPreset, isNotNull);

    await core.run(const StopAll());

    expect(core.now.anyRoleLive, isFalse);
    expect(core.now.runningPreset, isNull);
    for (final m in core.now.roles.values) {
      for (final s in m.values) {
        expect(s.run, RoleRun.off);
      }
    }
  });

  test(
    'FakeCore applies commands, emits latest state first, and provides levels and preview',
    () async {
      final core = FakeCore(delay: const Duration(milliseconds: 10));
      addTearDown(core.dispose);

      final firstState = await core.states.first;
      expect(firstState.devices, isNotEmpty);

      await core.run(const RenameDevice('pc-desk', 'Studio PC'));
      expect(core.now.devices.firstWhere((d) => d.id == 'pc-desk').name, 'Studio PC');

      final lv = await core.levels(RoleId.mic).first;
      expect(lv.length, 24);
      expect(lv.every((v) => v >= 0 && v <= 1), isTrue);

      final frame = await core.preview('phone-main').first;
      expect(frame.width, greaterThan(0));
      expect(frame.rgba.length, frame.width * frame.height * 4);
    },
  );
}

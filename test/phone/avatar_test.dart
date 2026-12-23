import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart' show RoleId, RoleRun;
import 'package:yfph/phone/avatar/avatar_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core() => FakeCore(start: FakeCore.connected(), delay: Duration.zero);

void main() {
  testWidgets('it starts as the fox, and changes while it runs', (t) async {
    final core = _core();
    await pumpScreen(t, const AvatarScreen(), core: core, size: const Size(390, 1300));
    expect(find.text('Tracking'), findsNothing);
    await t.tap(find.text('Start'));
    await t.pump(const Duration(milliseconds: 50));
    final me = core.now.me.id;
    expect(core.now.roles[me]![RoleId.avatar]!.run, RoleRun.on);
    await t.pump(const Duration(milliseconds: 50));
    expect(find.text('Tracking'), findsOneWidget);

    await t.tap(find.text('Robot'));
    await t.tap(find.text('Whole body'));
    await t.tap(find.text('Both'));
    await t.pump(const Duration(milliseconds: 50));
    final s = core.now.roles[me]![RoleId.avatar]!.settings;
    expect(s['model'], 'robot');
    expect(s['body'], true);
    expect(s['send_as'], 'webcam');
    expect(find.textContaining('port 39539'), findsNothing);

    await t.tap(find.text('Stop'));
    await t.pump(const Duration(milliseconds: 50));
    expect(core.recordedCommands.whereType<StopRole>().last.role, RoleId.avatar);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('an own avatar can be chosen and removed', (t) async {
    final core = _core();
    await pumpScreen(t, const AvatarScreen(), core: core, size: const Size(390, 1400));
    await t.pump(const Duration(milliseconds: 50));
    await t.tap(find.text('Seed'));
    await t.pump(const Duration(milliseconds: 50));
    await t.tap(find.text('Remove Seed'));
    await t.pumpAndSettle();
    await t.tap(find.text('Remove'));
    await t.pumpAndSettle();
    final told = core.recordedCommands.whereType<Tell>().map((c) => c.topic);
    expect(told, contains('avatar.remove'));
    expect(find.text('Remove Seed'), findsNothing);
  });

  testWidgets('without a computer it says so', (t) async {
    final core = FakeCore(start: FakeCore.empty(), delay: Duration.zero);
    await pumpScreen(t, const AvatarScreen(), core: core, size: const Size(390, 900));
    expect(find.textContaining('not connected'), findsOneWidget);
    expect(t.widget<YfPrimaryButton>(find.byType(YfPrimaryButton)).onTap, isNull);
  });

  testWidgets('it fits a small phone with large text', (t) async {
    await pumpScreen(t, const AvatarScreen(), core: _core(), size: const Size(320, 568), text: 1.6);
    expect(t.takeException(), isNull);
  });

  testWidgets('it looks like its picture', (t) async {
    final core = _core();
    await core.run(StartRole(core.now.me.id, RoleId.avatar, const {}));
    await shoot(
      t,
      'Avatar',
      const AvatarScreen(),
      core: core,
      size: const Size(390, 1040),
      darkOnly: true,
    );
  });
}

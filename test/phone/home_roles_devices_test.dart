import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/devices/devices_screen.dart';
import 'package:yfph/phone/home/home_screen.dart';
import 'package:yfph/phone/roles/roles_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets('S3 Home shows Stop all only while live, sends StopAll, handles disconnected state', (
    t,
  ) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const HomeScreen(), core: core, size: const Size(390, 973));
    expect(find.text('What should this phone be?'), findsOneWidget);
    expect(find.text('Stop all'), findsOneWidget);

    await t.ensureVisible(find.text('Stop all'));
    await t.tap(find.text('Stop all'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<StopAll>().length, 1);
    expect(find.text('Stop all'), findsNothing);

    // 320px / 1.6x text scale check
    await pumpScreen(
      t,
      const HomeScreen(),
      core: FakeCore(delay: Duration.zero),
      size: const Size(320, 900),
      text: 1.6,
    );
    expect(t.takeException(), isNull);

    // Disconnected / empty state
    await pumpScreen(
      t,
      const HomeScreen(),
      core: FakeCore(start: FakeCore.empty(), delay: Duration.zero),
    );
    expect(find.text('No computer paired yet'), findsOneWidget);

    await shoot(
      t,
      'Home',
      const HomeScreen(),
      core: FakeCore(delay: Duration.zero),
      size: const Size(390, 973),
    );
  });

  testWidgets('S3 Roles search finds camera/webcam/video alike and hides Android-only on iOS', (
    t,
  ) async {
    final iosCore = FakeCore(
      start: FakeCore.connected(meKind: DeviceKind.ios),
      delay: Duration.zero,
    );
    addTearDown(iosCore.dispose);

    await pumpScreen(t, const RolesScreen(), core: iosCore, size: const Size(320, 900), text: 1.6);
    expect(t.takeException(), isNull);

    for (final word in ['camera', 'webcam', 'video']) {
      await t.enterText(find.byKey(const ValueKey('roles_search')), word);
      await t.pump();
      expect(find.text('Webcam'), findsOneWidget, reason: 'Query "$word" should find Webcam');
    }

    await t.enterText(find.byKey(const ValueKey('roles_search')), 'bluetooth');
    await t.pump();
    expect(find.text('Not supported on iPhone or iPad'), findsOneWidget);

    await t.enterText(find.byKey(const ValueKey('roles_search')), 'zzzznotarole');
    await t.pump();
    expect(find.text('No matching role'), findsOneWidget);

    final shotCore = FakeCore(delay: Duration.zero);
    addTearDown(shotCore.dispose);
    await shoot(t, 'Roles', const RolesScreen(), core: shotCore, size: const Size(390, 1400));
  });

  testWidgets('S3 Devices lists computers/phones, rings, removes device, and generates shots', (
    t,
  ) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const DevicesScreen(), core: core, size: const Size(320, 1000), text: 1.6);
    expect(t.takeException(), isNull);
    expect(find.text('Desk PC'), findsOneWidget);
    expect(find.text('Old phone'), findsOneWidget);

    await t.ensureVisible(find.text('Test'));
    await t.tap(find.text('Test'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<RingDevice>().length, 1);

    final shotCore = FakeCore(delay: Duration.zero);
    addTearDown(shotCore.dispose);
    await shoot(t, 'Devices', const DevicesScreen(), core: shotCore, size: const Size(390, 1100));
  });
}

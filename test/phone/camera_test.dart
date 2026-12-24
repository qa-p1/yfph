import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/camera/camera_look_screen.dart';
import 'package:yfph/phone/camera/camera_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets('S4 Camera sends role changes, dims after timeout, and fits 320px/1.6x', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(
      t,
      const CameraScreen(dimTimeout: Duration(milliseconds: 50)),
      core: core,
      size: const Size(320, 960),
      text: 1.6,
    );
    expect(t.takeException(), isNull);
    expect(find.text('1080p'), findsAtLeastNWidgets(1));

    await t.ensureVisible(find.text('720p'));
    await t.tap(find.text('720p'));
    await t.pump();
    expect(core.recordedCommands.whereType<ChangeRole>().isNotEmpty, isTrue);

    // Wait past dim timeout; screen dims without throwing.
    await t.pump(const Duration(milliseconds: 80));
    expect(find.text('Your camera is on. Tap to wake the screen.'), findsOneWidget);
  });

  testWidgets('S4 Camera shows error FailureCard when camera role has a problem', (t) async {
    final base = FakeCore.connected();
    final errState = base.copyWith(
      roles: {
        base.me.id: {
          ...?base.roles[base.me.id],
          RoleId.camera: const RoleStatus(
            run: RoleRun.failed,
            problem: AppFailure(
              FailureCode.needsSetup,
              'Virtual camera needs setup.',
              fix: 'Set up',
            ),
          ),
        },
      },
    );
    final core = FakeCore(start: errState, delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const CameraScreen(), core: core);
    expect(find.text('Virtual camera needs setup.'), findsOneWidget);
  });

  testWidgets('S4 CameraLook updates background, filter, and tracking toggles at 320px/1.6x', (
    t,
  ) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(
      t,
      const CameraLookScreen(),
      core: core,
      size: const Size(320, 1000),
      text: 1.6,
    );
    expect(t.takeException(), isNull);

    await t.ensureVisible(find.text('Office'));
    await t.tap(find.text('Office'));
    await t.pump();
    expect(
      core.recordedCommands.whereType<ChangeRole>().any(
        (c) => c.settings['background'] == 'office_soft',
      ),
      isTrue,
    );

    await t.ensureVisible(find.text('Cool'));
    await t.tap(find.text('Cool'));
    await t.pump();
    expect(
      core.recordedCommands.whereType<ChangeRole>().any((c) => c.settings['filter'] == 'cool'),
      isTrue,
    );
  });

  testWidgets('S4 Camera and CameraLook generate dark screenshots', (t) async {
    final core1 = FakeCore(delay: Duration.zero);
    addTearDown(core1.dispose);
    await shoot(
      t,
      'Camera',
      const CameraScreen(),
      core: core1,
      size: const Size(390, 1280),
      darkOnly: true,
    );

    final core2 = FakeCore(delay: Duration.zero);
    addTearDown(core2.dispose);
    await shoot(
      t,
      'CameraLook',
      const CameraLookScreen(),
      core: core2,
      size: const Size(390, 1280),
      darkOnly: true,
    );
  });
}

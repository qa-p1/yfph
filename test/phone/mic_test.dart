import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/mic/mic_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets('S5 Mic toggles mute, switches to push-to-talk, and handles 320px/1.6x', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const MicScreen(), core: core, size: const Size(320, 1080), text: 1.6);
    expect(t.takeException(), isNull);
    expect(find.text("You're live"), findsOneWidget);

    await t.tap(find.text("You're live"));
    await t.pumpAndSettle();
    expect(
      core.recordedCommands.whereType<ChangeRole>().any((c) => c.settings['muted'] == true),
      isTrue,
    );
    expect(find.text('Muted'), findsWidgets);

    await t.ensureVisible(find.text('Push to talk'));
    await t.tap(find.text('Push to talk'));
    await t.pumpAndSettle();
    expect(find.text('Hold to talk'), findsOneWidget);
  });

  testWidgets('S5 Mic shows FailureCard on error and generates dark shot', (t) async {
    final base = FakeCore.connected();
    final errState = base.copyWith(
      roles: {
        base.me.id: {
          ...?base.roles[base.me.id],
          RoleId.mic: const RoleStatus(
            run: RoleRun.failed,
            problem: AppFailure(
              FailureCode.noPermission,
              'Microphone permission is needed.',
              fix: 'Open settings',
            ),
          ),
        },
      },
    );
    final errCore = FakeCore(start: errState, delay: Duration.zero);
    addTearDown(errCore.dispose);
    await pumpScreen(t, const MicScreen(), core: errCore);
    expect(find.text('Microphone permission is needed.'), findsOneWidget);

    final shotCore = FakeCore(delay: Duration.zero);
    addTearDown(shotCore.dispose);
    await shoot(
      t,
      'Mic',
      const MicScreen(),
      core: shotCore,
      size: const Size(390, 1280),
      darkOnly: true,
    );
  });
}

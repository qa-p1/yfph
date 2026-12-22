import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/main/main_screen.dart';
import 'package:yfph/phone/pair/pair_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets('S2 Main renders cleanly at 320px/1.6x and generates shots', (t) async {
    await pumpScreen(t, const MainScreen(), size: const Size(320, 680), text: 1.6);
    expect(t.takeException(), isNull);
    expect(find.text('Connect a computer'), findsOneWidget);
    expect(find.text('Look around first'), findsOneWidget);

    await shoot(t, 'Main', const MainScreen());
  });

  testWidgets('S2 Pair supports 6-digit paste, wrong_code error, and camera refusal fallback', (
    t,
  ) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    // Camera refused opens Type code automatically.
    await pumpScreen(
      t,
      const PairScreen(cameraAllowed: false),
      core: core,
      size: const Size(390, 844),
    );
    expect(find.byKey(const ValueKey('pair_digit_0')), findsOneWidget);

    // Pick a found device and paste wrong 6 digits -> shows FailureCard.
    await t.tap(find.text('Desk PC'));
    await t.pump();
    await t.enterText(find.byKey(const ValueKey('pair_digit_0')), '111111');
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<PairWithCode>().length, 1);
    expect(find.text(FailureCode.wrongCode.defaultMessage), findsOneWidget);
  });

  testWidgets('S2 Pair handles invalid QR link and generates dark shot', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    void Function(String)? triggerScan;
    await pumpScreen(
      t,
      PairScreen(
        cameraViewBuilder: (_, onScan) {
          triggerScan = onScan;
          return const SizedBox.expand();
        },
      ),
      core: core,
    );
    triggerScan!('https://example.com');
    await t.pumpAndSettle();
    expect(find.text(FailureCode.notOurs.defaultMessage), findsOneWidget);

    final shotCore = FakeCore(delay: Duration.zero);
    addTearDown(shotCore.dispose);
    await shoot(t, 'Pair', const PairScreen(), core: shotCore, darkOnly: true);
  });

  testWidgets('S2 Pair shows Nothing found after timeout when empty and works at 320px/1.6x', (
    t,
  ) async {
    final core = FakeCore(start: FakeCore.empty(), delay: Duration.zero);
    addTearDown(core.dispose);
    await pumpScreen(
      t,
      const PairScreen(notFoundTimeout: Duration(milliseconds: 20)),
      core: core,
      size: const Size(320, 800),
      text: 1.6,
    );
    await t.pump(const Duration(milliseconds: 50));
    expect(t.takeException(), isNull);
    expect(find.text('Nothing found'), findsOneWidget);
  });
}

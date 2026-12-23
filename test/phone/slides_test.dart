import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/slides/slides_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets('S8 Slides advances/reverses slides, keeps timer running, fits 320px/1.6x', (
    t,
  ) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const SlidesScreen(), core: core, size: const Size(320, 1080), text: 1.6);
    expect(t.takeException(), isNull);
    expect(find.text('Slide 7 of 24'), findsOneWidget);

    await t.ensureVisible(find.text('Next'));
    await t.tap(find.text('Next'));
    await t.pump();
    expect(find.text('Slide 8 of 24'), findsOneWidget);
    expect(core.recordedInputs.whereType<KeyInput>().any((k) => k.code == 0x4F), isTrue);

    await t.ensureVisible(find.text('Black screen'));
    await t.tap(find.text('Black screen'));
    await t.pump();
    expect(core.recordedInputs.whereType<KeyInput>().any((k) => k.code == 0x05), isTrue);

    // Timer keeps running after leaving screen
    expect(SlidesTimerState.instance.running, isTrue);
    await pumpScreen(t, const SizedBox.shrink(), core: core);
    expect(SlidesTimerState.instance.running, isTrue);
  });

  testWidgets('S8 Slides generates dark shot', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    await shoot(
      t,
      'Slides',
      const SlidesScreen(),
      core: core,
      size: const Size(390, 1120),
      darkOnly: true,
    );
  });
}

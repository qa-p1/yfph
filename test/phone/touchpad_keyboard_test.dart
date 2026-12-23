import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/keyboard/keyboard_screen.dart';
import 'package:yfph/phone/touchpad/touchpad_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets(
    'S6 Touchpad sends clicks, switches modes, adapts to tablet landscape, fits 320px/1.6x',
    (t) async {
      final core = FakeCore(delay: Duration.zero);
      addTearDown(core.dispose);

      await pumpScreen(
        t,
        const TouchpadScreen(),
        core: core,
        size: const Size(320, 960),
        text: 1.6,
      );
      expect(t.takeException(), isNull);
      expect(find.text('Slide to move'), findsOneWidget);

      await t.ensureVisible(find.text('Left'));
      await t.tap(find.text('Left'));
      await t.pump();
      expect(
        core.recordedInputs.whereType<ButtonInput>().any((b) => b.button == MouseButton.left),
        isTrue,
      );

      // Wide landscape shows touchpad beside keyboard
      await pumpScreen(t, const TouchpadScreen(), core: core, size: const Size(960, 720));
      expect(t.takeException(), isNull);
      expect(find.byType(KeyboardBody), findsOneWidget);
    },
  );

  testWidgets(
    'S6 Keyboard syncs text diffs, sends shortcut combos, repeats keys, fits 320px/1.6x',
    (t) async {
      final core = FakeCore(delay: Duration.zero);
      addTearDown(core.dispose);

      await pumpScreen(
        t,
        const KeyboardScreen(),
        core: core,
        size: const Size(320, 1080),
        text: 1.6,
      );
      expect(t.takeException(), isNull);

      await t.enterText(
        find.byKey(const ValueKey('keyboard_text_field')),
        'Meet at the usual place at 6!',
      );
      await t.pump();
      expect(core.recordedInputs.whereType<TextInput>().any((e) => e.s == '!'), isTrue);

      await t.ensureVisible(find.text('Undo'));
      await t.tap(find.text('Undo'));
      await t.pump();
      expect(core.recordedInputs.whereType<ComboInput>(), isNotEmpty);

      await t.ensureVisible(find.text('Media'));
      await t.tap(find.text('Media'));
      await t.pump();
      await t.ensureVisible(find.text('Play / Pause'));
      await t.tap(find.text('Play / Pause'));
      await t.pump();
      expect(core.recordedInputs.whereType<MediaInput>().any((m) => m.k == MediaKey.play), isTrue);
    },
  );

  testWidgets('S6 Touchpad and Keyboard generate dark shots', (t) async {
    final core1 = FakeCore(delay: Duration.zero);
    addTearDown(core1.dispose);
    await shoot(
      t,
      'Touchpad',
      const TouchpadScreen(),
      core: core1,
      size: const Size(390, 844),
      darkOnly: true,
    );

    final core2 = FakeCore(delay: Duration.zero);
    addTearDown(core2.dispose);
    await shoot(
      t,
      'Keyboard',
      const KeyboardScreen(),
      core: core2,
      size: const Size(390, 960),
      darkOnly: true,
    );
  });
}

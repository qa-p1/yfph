import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/shortcuts.dart';
import 'package:yfph/phone/keyboard/keyboard_screen.dart';
import 'package:yfph/phone/touchpad/touchpad_screen.dart';
import 'package:yfph/ui/shortcut_parts.dart';

import '../support/pump.dart';
import '../support/shots.dart';

ShortcutBook book() => ShortcutBook.parse(File('assets/shortcuts.json').readAsStringSync());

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

  testWidgets('typing, deleting, shortcuts and held modifiers', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    await pumpScreen(t, const KeyboardScreen(), core: core, size: const Size(320, 1400), text: 1.6);
    await t.pump();
    expect(t.takeException(), isNull);

    // The phone's own keyboard, in any language.
    final field = find.byKey(const ValueKey('live_field'));
    final guard = t.widget<TextField>(field).controller!.text;
    await t.enterText(field, '$guardनम');
    await t.enterText(field, '$guardन');
    final typed = core.recordedInputs.whereType<TextInput>().toList();
    expect((typed[0].s, typed[0].back), ('नम', 0));
    expect((typed[1].s, typed[1].back), ('', 1));
    await t.enterText(field, guard);
    // Deleting goes on in an empty line.
    await t.enterText(field, '');
    expect(core.recordedInputs.whereType<KeyInput>().map((k) => k.code), [0x2A, 0x2A]);

    core.recordedInputs.clear();
    await t.tap(find.text('q'));
    await t.pump();
    await t.tap(find.bySemanticsLabel('Shift'));
    await t.pump();
    await t.tap(find.text('W'));
    await t.pump();
    await t.tap(find.text('e'));
    expect(core.recordedInputs.whereType<TextInput>().map((k) => k.s).join(), 'qWe');

    // A tap on Ctrl counts once, a long press until it is tapped again.
    core.recordedInputs.clear();
    await t.tap(find.text('Ctrl'));
    await t.pump();
    await t.tap(find.text('c'));
    await t.pump();
    await t.tap(find.text('c'));
    await t.longPress(find.text('Alt'));
    await t.pump();
    await t.tap(find.text('Tab'));
    await t.pump();
    await t.tap(find.text('Tab'));
    await t.pump();
    expect(core.recordedInputs.whereType<ComboInput>().map((k) => k.codes), [
      [0xE0, 0x06],
      [0xE2, 0x2B],
      [0xE2, 0x2B],
    ]);
    expect(core.recordedInputs.whereType<TextInput>().single.s, 'c');

    // Held keys repeat.
    core.recordedInputs.clear();
    final held = await t.startGesture(t.getCenter(find.text('a')));
    await t.pump(const Duration(milliseconds: 420));
    await t.pump(const Duration(milliseconds: 40));
    await t.pump(const Duration(milliseconds: 40));
    await held.up();
    expect(core.recordedInputs.length, inInclusiveRange(3, 4));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('shortcuts follow the program in front', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    await pumpScreen(
      t,
      const KeyboardScreen(),
      core: core,
      overrides: [shortcutBookProvider.overrideWith((_) => book())],
    );
    await t.pump();
    expect(find.text('Zoom'), findsOneWidget);
    await t.tap(find.text('Raise hand'));
    expect(core.recordedInputs.whereType<ComboInput>().last.codes, [0xE2, 0x1C]);
    await t.tap(find.text('Everywhere'));
    await t.pump();
    await t.tap(find.text('Undo'));
    expect(core.recordedInputs.whereType<ComboInput>().last.codes, [0xE0, 0x1D]);
    await t.ensureVisible(find.text('Media'));
    await t.tap(find.text('Media'));
    await t.pump();
    await t.tap(find.bySemanticsLabel('Play or pause'));
    expect(core.recordedInputs.whereType<MediaInput>().single.k, MediaKey.play);
  });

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
      overrides: [shortcutBookProvider.overrideWith((_) => book())],
      size: const Size(390, 960),
      darkOnly: true,
    );
  });
}

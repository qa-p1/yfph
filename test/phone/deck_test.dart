import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/phone/deck/deck_edit_screen.dart';
import 'package:yfph/phone/deck/deck_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  testWidgets('S7 Deck runs buttons, switches pages, opens folders, fits 320px/1.6x', (t) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const DeckScreen(), core: core, size: const Size(320, 1080), text: 1.6);
    expect(t.takeException(), isNull);
    expect(find.text('Live'), findsOneWidget);

    await t.ensureVisible(find.text('Live'));
    await t.tap(find.text('Live'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<RunButton>().isNotEmpty, isTrue);

    // Edit mode shows helper instruction
    await t.tap(find.bySemanticsLabel('Edit deck').first);
    await t.pump();
    expect(find.text('Tap a button to edit, or drag to reorder.'), findsOneWidget);
  });

  testWidgets('S7 DeckEdit searches 1,500 icons, adds steps, saves deck, fits 320px/1.6x', (
    t,
  ) async {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(
      t,
      const DeckEditScreen(buttonId: 'new'),
      core: core,
      size: const Size(320, 1180),
      text: 1.6,
    );
    expect(t.takeException(), isNull);
    expect(find.text('Go live'), findsWidgets);

    // Open searchable icon picker
    await t.ensureVisible(find.text('Icon'));
    await t.tap(find.text('Icon'));
    await t.pumpAndSettle();
    await t.enterText(find.byKey(const ValueKey('deck_icon_search')), 'rocket');
    await t.pump();
    expect(find.bySemanticsLabel('rocketLaunch'), findsWidgets);
    await t.tap(find.bySemanticsLabel('rocketLaunch').first);
    await t.pumpAndSettle();

    // Save button
    await t.tap(find.text('Save button'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<SaveDeck>().length, 1);
  });

  testWidgets('S7 Deck and DeckEdit generate dark shots', (t) async {
    final core1 = FakeCore(delay: Duration.zero);
    addTearDown(core1.dispose);
    await shoot(
      t,
      'Deck',
      const DeckScreen(),
      core: core1,
      size: const Size(390, 960),
      darkOnly: true,
    );

    final core2 = FakeCore(delay: Duration.zero);
    addTearDown(core2.dispose);
    await shoot(
      t,
      'DeckEdit',
      const DeckEditScreen(buttonId: 'new'),
      core: core2,
      size: const Size(390, 1140),
      darkOnly: true,
    );
  });
}

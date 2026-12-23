import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/deck_change.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/deck/pc_deck_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core() => FakeCore(
  start: FakeCore.connected(meKind: DeviceKind.windows),
  delay: Duration.zero,
);

const _desk = Size(1100, 1700);

void main() {
  test('a page goes into a file and comes back', () {
    final page = FakeCore.prototypeDeck().pages.first;
    final back = pageOfFile(pageToFile(page), 5)!;
    expect(back.name, page.name);
    expect(back.buttons.length, page.buttons.length);
    expect(back.buttons.first.tap, page.buttons.first.tap);
    expect(back.id, isNot(page.id));
    expect(pageOfFile('{"a": 1}'.codeUnits, 5), isNull);
    expect(pageOfFile([255, 0, 3], 5), isNull);
  });

  testWidgets('dropping a button on another one makes a folder', (t) async {
    final core = _core();
    await pumpScreen(t, const PcDeckScreen(), core: core, size: _desk);
    await t.pump();
    final g = await t.startGesture(t.getCenter(find.text('Browser')));
    final to = t.getRect(find.text('Snip'));
    await g.moveBy(const Offset(20, 0));
    await t.pump();
    // The middle of the tile, not of its text.
    final tile = t.getRect(
      find.ancestor(of: find.text('Snip'), matching: find.byType(DragTarget<Object>)),
    );
    final from = t.getRect(
      find.ancestor(of: find.text('Browser'), matching: find.byType(DragTarget<Object>)),
    );
    expect(tile.contains(to.center), isTrue);
    await g.moveTo(tile.center + (t.getCenter(find.text('Browser').first) - from.center));
    await t.pump();
    await g.up();
    await t.pump();
    final deck = core.recordedCommands.whereType<SaveDeck>().last.deck;
    final folder = deck.pages.first.buttons.where((b) => b.id == 'folder_snip').single;
    expect([for (final b in folder.folder!) b.id], ['snip', 'browser']);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a kind of step is dropped on a button, and a script is allowed here', (t) async {
    final core = _core();
    await pumpScreen(t, const PcDeckScreen(), core: core, size: _desk);
    await t.pump();
    final pill = find.text('Lock the computer');
    await t.ensureVisible(pill);
    await t.pump();
    final g = await t.startGesture(t.getCenter(pill));
    await g.moveBy(const Offset(-30, 0));
    await t.pump();
    await g.moveTo(t.getCenter(find.text('Lock', skipOffstage: true).first));
    await t.pump();
    await g.up();
    await t.pump();
    await t.pump();
    expect(core.now.deck.button('lock')!.tap.length, 2);
    await core.run(
      SaveDeck(
        core.now.deck.put(
          core.now.deck
              .button('live')!
              .copyWith(
                tap: const [
                  DeckStep(kind: 'script', args: {'path': '/a.sh'}),
                ],
              ),
          page: 'streaming',
        ),
      ),
    );
    await t.pump();
    await t.ensureVisible(find.text('Live').first);
    await t.tap(find.text('Live').first);
    await t.pump();
    await t.ensureVisible(find.text('Allow its script'));
    await t.tap(find.text('Allow its script'));
    await t.pump();
    expect(core.now.deck.button('live')!.scriptAllowed, isTrue);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the keyboard chooses and moves buttons', (t) async {
    final core = _core();
    await pumpScreen(t, const PcDeckScreen(), core: core, size: _desk);
    await t.pump();
    await t.tap(find.text('Live').first);
    for (var i = 0; i < 12; i++) {
      await t.sendKeyEvent(LogicalKeyboardKey.tab);
      await t.pump();
      if (Focus.maybeOf(t.element(find.text('Break')))?.hasFocus ?? false) break;
    }
    await t.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await t.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
    await t.pump();
    expect(core.now.deck.pages.first.buttons[1].id, 'live');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('it looks like its picture and fits a small window', (t) async {
    final core = _core();
    await shoot(
      t,
      'PCDeck',
      const YfphApp(initialLocation: '/desk/deck'),
      core: core,
      size: const Size(1280, 820),
    );
    await t.pumpWidget(const SizedBox());
    await pumpScreen(t, const PcDeckScreen(), core: _core(), size: const Size(400, 800), text: 1.6);
    await t.pump();
    expect(t.takeException(), isNull);
    await t.pumpWidget(const SizedBox());
  });
}

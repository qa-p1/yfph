import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/phone/screens/screen_view.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/draw/draw_screen.dart';
import 'package:yfph/phone/gamepad/stream_screen.dart';
import 'package:yfph/phone/screens/extended_screen.dart';
import 'package:yfph/phone/screens/remote_screen.dart';
import 'package:yfph/phone/screens/screen_parts.dart';
import 'package:yfph/phone/screens/screens_screen.dart';
import 'package:yfph/ui/desk_map.dart';

import '../support/pump.dart';
import '../support/shots.dart';

const _small = Size(320, 568);

void main() {
  FakeCore fake() {
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    addTearDown(core.dispose);
    return core;
  }

  final pages = <String, (Widget, Size, bool)>{
    'Screens': (const ScreensScreen(), const Size(390, 938), false),
    'Extended': (const ExtendedScreen(), const Size(844, 390), true),
    'Remote': (const RemoteScreen(), const Size(390, 863), true),
    'Stream': (const StreamScreen(), const Size(844, 390), true),
    'Draw': (const DrawScreen(), const Size(1180, 820), true),
  };

  for (final MapEntry(key: name, value: (page, size, dark)) in pages.entries) {
    testWidgets('$name looks like its picture', (t) async {
      await shoot(t, name, page, core: fake(), size: size, darkOnly: dark);
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    });

    testWidgets('$name fits a small phone with large text', (t) async {
      await pumpScreen(t, page, core: fake(), size: _small, text: 1.6);
      await t.pump(const Duration(milliseconds: 50));
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    });
  }

  testWidgets('dragging the phone to the left of the computer is kept', (t) async {
    final core = fake();
    await pumpScreen(t, const ScreensScreen(), core: core, size: const Size(390, 938));
    await t.pump();
    final phone = find.byKey(const ValueKey('me'));
    await t.drag(phone, const Offset(-260, 0));
    await t.pump();
    expect(core.now.settings['role.screen'], containsPair('side', 'left'));
    // Up works too, and does not scroll the page.
    await t.pump(const Duration(seconds: 1));
    await t.drag(phone, const Offset(110, -120));
    await t.pump();
    expect(core.now.settings['role.screen'], containsPair('side', 'above'));
  });

  testWidgets('touching the picture of the PC clicks at that point', (t) async {
    final core = fake();
    await pumpScreen(t, const RemoteScreen(), core: core, size: const Size(390, 863));
    await t.pump();
    core.recordedInputs.clear();
    final view = t.getRect(find.byType(ScreenView));
    await t.tapAt(view.topLeft + Offset(view.width * 0.25, view.height * 0.75));
    final p = core.recordedInputs.whereType<PointInput>().first;
    expect(p.x, closeTo(0.25, 0.01));
    expect(p.y, closeTo(0.75, 0.01));
    expect(p.on, 'remote');
    expect(core.recordedInputs.whereType<ButtonInput>().length, 2);
    // Zoomed in, the same place of the glass is another place of the picture.
    core.recordedInputs.clear();
    await t.tap(find.bySemanticsLabel('Zoom in'));
    await t.pump();
    await t.tapAt(view.topLeft + Offset(view.width * 0.25, view.height * 0.75));
    final z = core.recordedInputs.whereType<PointInput>().last;
    expect(z.x, closeTo(0.375, 0.01));
    expect(z.y, closeTo(0.625, 0.01));
    await t.pumpWidget(const SizedBox());
    await t.pump();
    expect(core.recordedCommands.whereType<StopRole>().map((c) => c.role), contains(RoleId.remote));
  });

  testWidgets('a pen draws with pressure, and the hand beside it does nothing', (t) async {
    final core = fake();
    await pumpScreen(t, const DrawScreen(), core: core, size: const Size(1180, 820));
    await t.pump();
    core.recordedInputs.clear();
    final pen = await t.createGesture(kind: PointerDeviceKind.stylus, pointer: 7);
    await pen.downWithCustomEvent(
      const Offset(500, 430),
      const PointerDownEvent(
        pointer: 7,
        kind: PointerDeviceKind.stylus,
        position: Offset(500, 430),
        pressure: 0.5,
      ),
    );
    final palm = await t.startGesture(const Offset(620, 520), pointer: 9);
    await palm.moveBy(const Offset(30, 0));
    await palm.up();
    await pen.up();
    final pens = core.recordedInputs.whereType<PenInput>().toList();
    expect(pens.first.down, isTrue);
    expect(pens.first.on, 'draw');
    expect(pens.first.pressure, inExclusiveRange(0, 0.5));
    expect(pens.last.down, isFalse);
    expect(core.recordedInputs.whereType<ButtonInput>(), isEmpty);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('drawing on the whiteboard, undo and the empty page', (t) async {
    final core = fake();
    await pumpScreen(t, const DrawScreen(), core: core, size: const Size(1180, 820));
    await t.tap(find.text('Whiteboard'));
    await t.pump();
    await t.dragFrom(const Offset(400, 400), const Offset(150, 60));
    await t.pump();
    await t.tap(find.text('Undo'));
    await t.pump();
    await t.tap(find.text('Redo'));
    await t.pump();
    expect(t.takeException(), isNull);
    await t.pumpWidget(const SizedBox());
  });

  test('an extra screen has the shape of the phone and is never too small', () {
    final s = extraSize(const Size(844, 390));
    expect(s.width / s.height, closeTo(844 / 390, 0.03));
    expect(s.shortestSide, greaterThanOrEqualTo(480));
    expect(extraSize(const Size(1180, 820), pixelRatio: 2), const Size(1770, 1230));
  });

  test('screens stand beside each other without covering one', () {
    const pc = Rect.fromLTWH(0, 0, 1920, 1080);
    final at = DeskMap.layout(const [
      DeskScreen(id: 'pc', name: 'PC', at: pc),
      DeskScreen(id: 'a', name: 'A', size: Size(800, 400)),
      DeskScreen(id: 'b', name: 'B', size: Size(600, 600)),
    ]);
    expect(at['a']!.left, 1920);
    expect(at['b']!.left, 2720);
    expect(DeskMap.snap({'pc': pc}, const Offset(900, -300)), ('pc', Side.above));
  });
}

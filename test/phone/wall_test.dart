import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/wall/shelf.dart';
import 'package:yfph/ui/wall_parts.dart';
import 'package:yfph/phone/wall/wall_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([Map<String, Object?> settings = const {}]) {
  final c = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
  if (settings.isNotEmpty) c.run(SaveSettings(settings));
  return c;
}

final _evening = DateTime(2026, 12, 22, 21, 47);

void main() {
  test('what comes next is said the way people say it', () {
    final now = DateTime(2026, 12, 22, 21, 47);
    String say(DateTime at, {bool all = false, bool day24 = true}) =>
        whenText(at, now, allDay: all, day24: day24);
    expect(say(DateTime(2026, 12, 22, 22, 5)), 'at 22:05');
    expect(say(DateTime(2026, 12, 22, 21, 30)), 'now');
    expect(say(DateTime(2026, 12, 23, 9)), 'tomorrow at 9:00');
    expect(say(DateTime(2026, 12, 23, 14, 30), day24: false), 'tomorrow at 2:30 pm');
    expect(say(DateTime(2026, 12, 25), all: true), 'on Friday');
    expect(say(DateTime(2027, 1, 4), all: true), 'on January 4');
    expect(clockText(DateTime(2026, 1, 1, 0, 5), day24: false), '12:05');
  });

  test('the lamp goes from white to candle light', () {
    final white = lampColor(0);
    final warm = lampColor(100);
    expect(white.b, greaterThan(0.95));
    expect(warm.b, lessThan(0.2));
    expect(warm.r, 1);
    expect(warm.g, lessThan(white.g));
  });

  testWidgets('a mark is drawn cell by cell inside a white rectangle', (t) async {
    await t.binding.setSurfaceSize(const Size(400, 600));
    addTearDown(() => t.binding.setSurfaceSize(null));
    final key = GlobalKey();
    final cells = List.filled(36, false)..[7] = true;
    await t.pumpWidget(
      MaterialApp(
        home: RepaintBoundary(
          key: key,
          child: MarkView(cells: cells, across: 6),
        ),
      ),
    );
    final box = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await t.runAsync(() async {
      final image = await box.toImage();
      final data = (await image.toByteData(format: ui.ImageByteFormat.rawRgba))!;
      int at(double x, double y) => data.getUint8((y.round() * 400 + x.round()) * 4);
      final r = markOn(const Size(400, 600), EdgeInsets.zero);
      expect(r, const Rect.fromLTRB(36, 36, 364, 564));
      expect(at(10, 10), 0, reason: 'black around it');
      expect(at(r.left + 10, r.top + 10), 255);
      // The second cell of the second row.
      expect(at(r.left + r.width / 6 * 1.5, r.top + r.height / 6 * 1.5), 0);
      expect(at(r.left + r.width / 6 * 2.5, r.top + r.height / 6 * 1.5), 255);
    });
  });

  testWidgets('the page joins the wall, shows its mark, and leaves again', (t) async {
    final core = _core();
    await pumpScreen(t, const WallScreen(), core: core);
    await t.pump();
    Iterable<Tell> told() => core.recordedCommands.whereType<Tell>();
    final join = told().firstWhere((h) => h.topic == 'wall.join').v;
    expect(join['w'], 390.0);
    expect((join['mark']! as Map)['w'], closeTo(390 * 0.82, 0.01));
    expect(find.text('Line them up'), findsOneWidget);

    core.say('wall.mark', {'cells': List.filled(36, true), 'across': 6});
    await t.pump();
    await t.pump();
    expect(find.byType(MarkView), findsOneWidget);
    core.say('wall.mark', {'cells': null, 'across': 6});
    await t.pump();
    await t.pump();
    expect(find.byType(MarkView), findsNothing);

    // Another tab is no part of the wall.
    await t.tap(find.text('Clock'));
    await t.pump();
    await t.pump();
    expect(told().map((h) => h.topic), contains('wall.leave'));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('when the wall starts, this device fills itself with its part', (t) async {
    final core = _core();
    await pumpScreen(t, const WallScreen(), core: core);
    await t.pump();
    core.say('wall', {
      'ratio': 2.0,
      'showing': true,
      'tiles': [
        {'id': core.now.me.id, 'name': 'Me', 'x': 0.25, 'y': 0.5, 'w': 0.5, 'h': 0.5},
        {'id': 'b', 'name': 'B', 'x': 0.75, 'y': 0.5, 'w': 0.5, 'h': 0.5},
      ],
    });
    await t.pump();
    await t.pump();
    await t.pump();
    expect(find.byType(WallPart), findsOneWidget);
    expect(core.now.roles[core.now.me.id]?[RoleId.wall]?.run, RoleRun.on);
    await t.tap(find.byType(WallPart));
    await t.pump();
    await t.tap(find.text('Close'));
    await t.pump();
    await t.pump();
    await t.pump();
    expect(find.byType(WallPart), findsNothing);
    expect(find.text('Wall and frame'), findsOneWidget);
    expect(core.now.roles[core.now.me.id]?[RoleId.wall]?.run ?? RoleRun.off, RoleRun.off);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('one photo lines everything up', (t) async {
    await pumpScreen(t, const WallScreen(), core: _core());
    await t.pump();
    await t.tap(find.text('Line them up'));
    await t.pumpAndSettle();
    await t.tap(find.text('Take the photo'));
    await t.pumpAndSettle();
    expect(find.text('Lined up. The picture is on all of them.'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('every tab fits a small phone with large text', (t) async {
    for (final tab in ['wall', 'frame', 'clock', 'light']) {
      await pumpScreen(
        t,
        WallScreen(now: () => _evening),
        core: _core({'wall.tab': tab}),
        size: const Size(320, 640),
        text: 1.6,
      );
      await t.pump(const Duration(milliseconds: 100));
      expect(t.takeException(), isNull, reason: tab);
    }
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('pictures', (t) async {
    for (final tab in ['wall', 'frame', 'clock', 'light']) {
      await shoot(t, 'Wall-$tab', WallScreen(now: () => _evening), core: _core({'wall.tab': tab}));
    }
    await t.pumpWidget(const SizedBox());
  });
}

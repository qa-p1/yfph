import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/lullaby.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/watch/area_draw.dart';
import 'package:yfph/phone/watch/clips.dart';
import 'package:yfph/phone/watch/watch_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core() => FakeCore(start: FakeCore.connected(), delay: Duration.zero);

Iterable<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((t) => t.topic == topic);

void main() {
  test('lullabies are whole WAVE files that fit together at their ends', () {
    for (final l in Lullaby.values) {
      final wav = lullabyWav(l);
      expect(String.fromCharCodes(wav.sublist(0, 4)), 'RIFF');
      final v = ByteData.sublistView(wav);
      final n = (wav.length - 44) ~/ 2;
      expect(v.getUint32(40, Endian.little), n * 2);
      expect(n / 22050, greaterThan(10), reason: l.label);
      int at(int i) => v.getInt16(44 + i * 2, Endian.little);
      var most = 0;
      var jump = 0;
      for (var i = 1; i < n; i++) {
        most = at(i).abs() > most ? at(i).abs() : most;
        jump = (at(i) - at(i - 1)).abs() > jump ? (at(i) - at(i - 1)).abs() : jump;
      }
      expect(most, inInclusiveRange(6000, 32000), reason: l.label);
      expect((at(0) - at(n - 1)).abs(), lessThanOrEqualTo(jump), reason: '${l.label} has no click');
    }
  });

  test('a drawn line keeps its shape with few points', () {
    final line = [for (var i = 0; i < 400; i++) Offset(i / 400, .5)];
    final few = thin(line);
    expect(few.length, inInclusiveRange(70, 76));
    expect(few.first, 0);
    expect(few[few.length - 2], closeTo(.98, .03));
    expect(thin(line.sublist(0, 2)), isEmpty);
  });

  test('films say when they were', () {
    final now = DateTime(2026, 12, 23, 7, 30);
    expect(clipTime(DateTime(2026, 12, 23, 1, 52), 14, now), '01:52, 14 seconds');
    expect(clipTime(DateTime(2026, 12, 21, 23, 40), 1, now), 'Monday 21.12., 23:40, 1 second');
  });

  testWidgets('another phone that watches is shown and can be changed from here', (t) async {
    final core = _core();
    await pumpScreen(t, const WatchScreen(), core: core);
    await t.pump();
    expect(find.textContaining('Living room, '), findsOneWidget);
    expect(find.text('Night view'), findsOneWidget);
    expect(find.text('Moved around'), findsOneWidget);
    await t.tap(find.text('Light'));
    await t.pump();
    var set = _told(core, 'watch.set').last.v;
    expect(set['phone'], 'living');
    expect(set['patch'], {'light': true});
    await t.tap(find.text('Baby'));
    await t.pump();
    expect(find.text('Crying'), findsOneWidget);
    await t.tap(find.text('Lullaby'));
    await t.pumpAndSettle();
    await t.tap(find.text('Rain'));
    await t.pump();
    set = _told(core, 'watch.set').last.v;
    expect(set['patch'], {'lullaby': 'rain'});
    await t.tapAt(const Offset(200, 40));
    await t.pumpAndSettle();
    // Listening is the sound of that room, not of the computer.
    await t.ensureVisible(find.text('Listen'));
    await t.tap(find.text('Listen'));
    await t.pump();
    final sound = core.now.roles[core.now.me.id]![RoleId.pcSound]!;
    expect((sound.run, sound.settings['source']), (RoleRun.on, 'living'));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('an area is drawn with a finger, and the page stays where it is', (t) async {
    final core = _core();
    await pumpScreen(t, const WatchScreen(), core: core);
    await t.pump();
    await t.tap(find.bySemanticsLabel('Draw the area'));
    await t.pump();
    final box = t.getRect(find.byType(AreaDraw));
    final g = await t.startGesture(box.center - const Offset(60, 60));
    for (final to in const [Offset(0, 90), Offset(90, 0), Offset(0, -80)]) {
      for (var i = 0; i < 6; i++) {
        await g.moveBy(to / 6);
      }
    }
    await g.up();
    await t.pump();
    final area = (_told(core, 'watch.set').last.v['patch']! as Map)['area'] as List;
    expect(area.length, greaterThan(20));
    expect(area.every((v) => v is double && v >= 0 && v <= 1), isTrue);
    expect(t.getRect(find.byType(AreaDraw)), box);
    expect(find.bySemanticsLabel('Draw the area'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('this phone watches, goes dark by itself, and stops', (t) async {
    final core = _core();
    core.answers['watch'] = (_) => const {'cams': <Object?>[], 'clips': <Object?>[]};
    await pumpScreen(t, const WatchScreen(), core: core);
    await t.pump();
    await t.tap(find.text('Watch with this phone'));
    await t.pump();
    await t.pump();
    expect(core.now.roles[core.now.me.id]![RoleId.watch]!.run, RoleRun.on);
    expect(find.text('Watching'), findsOneWidget);
    await t.tap(find.text('Light'));
    await t.pump();
    expect(core.now.roles[core.now.me.id]![RoleId.watch]!.settings['light'], true);
    await t.pump(const Duration(seconds: 46));
    expect(find.textContaining('This phone is watching.'), findsOneWidget);
    await t.tapAt(const Offset(200, 400));
    await t.pump();
    expect(find.textContaining('This phone is watching.'), findsNothing);
    await t.tap(find.text('Stop watching'));
    await t.pump();
    await t.pump();
    expect(core.now.roles[core.now.me.id]?[RoleId.watch]?.run ?? RoleRun.off, RoleRun.off);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the page looks like its picture', (t) async {
    await shoot(
      t,
      'Watch',
      const WatchScreen(),
      core: _core(),
      size: const Size(390, 966),
      darkOnly: true,
    );
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('it works on small screens with large text', (t) async {
    await pumpScreen(t, const WatchScreen(), core: _core(), size: const Size(320, 640), text: 1.6);
    await t.pump();
    expect(t.takeException(), isNull);
    await t.pumpWidget(const SizedBox());
  });
}

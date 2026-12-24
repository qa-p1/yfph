import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/snapper.dart';
import 'package:yfph/phone/shoot/film_roll.dart';
import 'package:yfph/phone/shoot/shoot_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core() => FakeCore(start: FakeCore.connected(), delay: Duration.zero);

Iterable<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((t) => t.topic == topic);

/// Lets real files be written, then shows what came of it.
Future<void> _settle(WidgetTester t) async {
  for (var i = 0; i < 8; i++) {
    await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 15)));
    await t.pump(const Duration(milliseconds: 60));
  }
}

void main() {
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('yfph_shoot'));
  tearDown(() => dir.deleteSync(recursive: true));

  test('lengths are said in words', () {
    expect(howLong(4), '4 seconds');
    expect(howLong(1), '1 second');
    expect(howLong(2.5), '2.5 seconds');
    expect(howLong(80), '1 minute 20 seconds');
    expect(howLong(7200), '2 hours');
  });

  test('the film is made of the photos that are left, in their order', () async {
    final core = _core();
    final roll = FilmRoll(core, 'stop', place: () async => dir);
    final photo = await SampleSnapper().shoot();
    for (var i = 0; i < 5; i++) {
      await roll.add(photo);
    }
    roll
      ..removeAt(1)
      ..move(3, 0);
    expect([for (final s in roll.shots) s.n], [5, 1, 3, 4]);
    expect(roll.seconds(2), 2);
    final got = await roll.make(fps: 2, name: 'Stop motion', keep: true);
    expect(got['secs'], 2);
    final film = _told(core, 'shoot.film').single.v;
    expect(film['order'], [5, 1, 3, 4]);
    expect((film['fps'], film['keep']), (2, true));
    final sent = [for (final f in _told(core, 'shoot.frame')) f.v['n']];
    expect(sent, containsAll([5, 1, 3, 4]));
    expect(roll.count, 0);
    expect(dir.listSync(recursive: true).whereType<File>(), isEmpty);
    roll.dispose();
  });

  test('photos wait while the computer is away', () async {
    final core = _core();
    var away = true;
    core.answers['shoot.frame'] = (_) =>
        away ? throw AppFailure.fromCode(FailureCode.linkLost) : const {};
    final roll = FilmRoll(core, 'lapse', place: () async => dir, keepFiles: false);
    final photo = await SampleSnapper().shoot();
    await roll.add(photo);
    await roll.add(photo);
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect(roll.waiting, 2);
    expect(roll.shots.every((s) => s.file.existsSync()), isTrue);
    away = false;
    await Future<void>.delayed(const Duration(milliseconds: 3200));
    expect(roll.waiting, 0);
    // Only the last one is still on the phone.
    expect([for (final s in roll.shots) s.file.existsSync()], [false, true]);
    roll.dispose();
  });

  testWidgets('stop motion: take, take back, and make the film', (t) async {
    final core = _core();
    final roll = FilmRoll(core, 'stop', place: () async => dir);
    await pumpScreen(
      t,
      const ShootScreen(),
      core: core,
      overrides: [stopMotionProvider.overrideWithValue(roll)],
    );
    await _settle(t);
    expect(find.text('No frames yet.'), findsOneWidget);
    for (var i = 0; i < 3; i++) {
      await t.tap(find.bySemanticsLabel('Take a photo'));
      await _settle(t);
    }
    expect(roll.count, 3);
    expect(find.textContaining('3 frames, '), findsOneWidget);
    await t.tap(find.bySemanticsLabel('Take the last one back'));
    await _settle(t);
    expect(find.textContaining('2 frames, '), findsOneWidget);
    await t.ensureVisible(find.text('Make the film'));
    await t.tap(find.text('Make the film'));
    await _settle(t);
    await _settle(t);
    expect(find.textContaining('is in Videos on'), findsOneWidget);
    await t.ensureVisible(find.textContaining('Open it on'));
    await t.tap(find.textContaining('Open it on'));
    await _settle(t);
    expect(_told(core, 'shoot.open').single.v['path'], '/film.mp4');
    await t.pumpWidget(const SizedBox());
    roll.dispose();
  });

  testWidgets('a time-lapse says how long it gets, and ends when the battery is empty', (t) async {
    final core = _core();
    final roll = FilmRoll(core, 'lapse', place: () async => dir, keepFiles: false);
    var level = 80;
    await pumpScreen(
      t,
      const ShootScreen(),
      core: core,
      overrides: [
        timeLapseProvider.overrideWithValue(roll),
        shootBatteryProvider.overrideWithValue(() async => (level, false)),
      ],
    );
    await _settle(t);
    await t.tap(find.text('Time-lapse'));
    await t.pump();
    expect(find.text('360 photos become a film of 15 seconds.'), findsOneWidget);
    await t.ensureVisible(find.text('10 s'));
    await t.tap(find.text('10 s'));
    await t.pump();
    expect(find.text('180 photos become a film of 7.5 seconds.'), findsOneWidget);
    await t.tap(find.bySemanticsLabel('Start the time-lapse'));
    await _settle(t);
    expect(find.text('Running'), findsOneWidget);
    expect(roll.count, 1);
    level = 4;
    // The clock of the test stands still, so every wait is longer than the one before.
    for (var i = 0; i < 40 && roll.count > 0; i++) {
      await t.pump(const Duration(seconds: 10));
      await _settle(t);
    }
    await _settle(t);
    expect(find.textContaining('The battery is nearly empty'), findsOneWidget);
    expect(find.text('Running'), findsNothing);
    expect(core.now.roles[core.now.me.id]?[RoleId.shoot]?.run ?? RoleRun.off, RoleRun.off);
    expect((_told(core, 'shoot.film').single.v['order']! as List).length, 5);
    await t.pumpWidget(const SizedBox());
    roll.dispose();
  });

  testWidgets('remote: the computer and a hand press the button', (t) async {
    final core = _core();
    var up = false;
    core.answers['shoot.hand'] = (_) => {'up': up};
    await pumpScreen(t, const ShootScreen(), core: core);
    await _settle(t);
    await t.tap(find.text('Remote'));
    await t.pump();
    expect(_told(core, 'shoot.ready').last.v['on'], true);
    core.say('shoot.now', const {});
    await t.pump();
    expect(find.text('3'), findsOneWidget);
    await t.pump(const Duration(seconds: 1));
    expect(find.text('2'), findsOneWidget);
    await t.pump(const Duration(seconds: 2));
    await _settle(t);
    expect(_told(core, 'shoot.photo').length, 1);
    expect(find.textContaining('The photo is in Pictures on'), findsOneWidget);
    await t.ensureVisible(find.text('A raised hand takes it'));
    await t.tap(find.text('A raised hand takes it'));
    await t.pump();
    await _settle(t);
    up = true;
    await t.pump(const Duration(milliseconds: 500));
    await _settle(t);
    await t.pump(const Duration(seconds: 3));
    await _settle(t);
    expect(_told(core, 'shoot.photo').length, greaterThanOrEqualTo(2));
    await t.pumpWidget(const SizedBox());
    expect(_told(core, 'shoot.ready').last.v['on'], false);
  });

  testWidgets('the page looks like its picture, and fits small screens', (t) async {
    final core = _core();
    final roll = FilmRoll(core, 'stop', place: () async => dir);
    final photo = await t.runAsync(() => SampleSnapper().shoot());
    await t.runAsync(() async {
      for (var i = 0; i < 48; i++) {
        await roll.add(photo!);
      }
    });
    final o = [stopMotionProvider.overrideWithValue(roll)];
    await shoot(
      t,
      'Shoot',
      const ShootScreen(),
      core: core,
      size: const Size(390, 844),
      darkOnly: true,
      overrides: o,
    );
    await t.pumpWidget(const SizedBox());
    for (final (tab, name) in [('lapse', 'Shoot-lapse'), ('remote', 'Shoot-remote')]) {
      await core.run(SaveSettings({'shoot.tab': tab}));
      await shoot(
        t,
        name,
        const ShootScreen(),
        core: core,
        size: const Size(390, 844),
        darkOnly: true,
        overrides: o,
      );
      await t.pumpWidget(const SizedBox());
    }
    for (final tab in ['Time-lapse', 'Stop motion', 'Remote']) {
      await pumpScreen(
        t,
        const ShootScreen(),
        core: core,
        size: const Size(320, 640),
        text: 1.6,
        overrides: o,
      );
      await _settle(t);
      await t.tap(find.text(tab));
      await t.pump();
      expect(t.takeException(), isNull, reason: tab);
      await t.pumpWidget(const SizedBox());
    }
    roll.dispose();
  });
}

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart' as m;
import 'package:yfph/core/models.dart' show RoleId;
import 'package:yfph/media/access_sender.dart';
import 'package:yfph/phone/access/access_screen.dart';
import 'package:yfph/phone/access/scan.dart';
import 'package:yfph/phone/access/switches_screen.dart';
import 'package:yfph/ui/one_hand.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([Map<String, Object?> patch = const {}]) {
  final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
  final was = core.answers['access']!;
  core.answers['access'] = (v) => {...?was(v), ...patch};
  return core;
}

void main() {
  test('scanning reaches every button', () {
    const rows = [4, 4, 4, 3, 1];
    for (var row = 0; row < rows.length; row++) {
      for (var item = 0; item < rows[row]; item++) {
        final s = Scan([...rows]);
        for (var i = 0; i < row; i++) {
          s.next();
        }
        var got = s.pick();
        if (got == null) {
          for (var i = 0; i < item; i++) {
            s.next();
          }
          got = s.pick();
        }
        expect(got, (row, item));
      }
    }
    // The wrong row is left by waiting.
    final s = Scan([...rows])..pick();
    for (var i = 0; i < 4; i++) {
      s.next();
    }
    expect((s.row, s.item), (0, null));
  });

  test('the camera and the mic are only used for what is on', () {
    expect(AccessSender.usesFace(const {'voice': true}), isFalse);
    expect(AccessSender.usesFace(const {'eyes': true}), isTrue);
    expect(AccessSender.usesVoice(const {'head': true}), isFalse);
  });

  testWidgets('head and voice share one role, and the last one ends it', (t) async {
    final core = _core();
    await pumpScreen(t, const AccessScreen(), core: core, size: const Size(390, 1300));
    await t.pump();
    Future<void> tap(String text) async {
      await t.tap(find.text(text));
      await t.pump();
      await t.pump(const Duration(milliseconds: 50));
    }

    await tap('Move with my head');
    final start = core.recordedCommands.whereType<StartRole>().single;
    expect(
      (start.role, start.settings['head'], start.settings['voice']),
      (RoleId.access, true, false),
    );
    expect(find.text('Your face is seen'), findsOneWidget);
    await tap('Voice control');
    expect(core.recordedCommands.whereType<ChangeRole>().last.settings['voice'], true);
    expect(find.text('Clicked Send'), findsOneWidget);
    await tap('Move with my head');
    expect(core.recordedCommands.whereType<StopRole>(), isEmpty);
    await tap('Voice control');
    expect(core.recordedCommands.whereType<StopRole>(), hasLength(1));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the big buttons click, scroll and go back', (t) async {
    final core = _core();
    await pumpScreen(t, const AccessScreen(), core: core, size: const Size(390, 1300));
    await t.pump();
    await t.tap(find.text('Click'));
    expect(core.recordedInputs.whereType<m.ButtonInput>(), hasLength(2));
    await t.tap(find.text('Scroll'));
    await t.pump();
    expect(core.recordedInputs.whereType<m.ScrollInput>(), hasLength(4));
    final hold = await t.startGesture(t.getCenter(find.text('Scroll')));
    await t.pump(const Duration(milliseconds: 600));
    await t.pump(const Duration(seconds: 1));
    await hold.up();
    final n = core.recordedInputs.whereType<m.ScrollInput>().length;
    expect(n, greaterThan(12));
    await t.pump(const Duration(seconds: 1));
    expect(core.recordedInputs.whereType<m.ScrollInput>(), hasLength(n));
    await t.tap(find.text('Back'));
    expect(core.recordedInputs.whereType<m.ComboInput>().single.codes, hasLength(2));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('one switch: the light goes on by itself, a press chooses', (t) async {
    final core = _core();
    await pumpScreen(t, const SwitchesScreen(), core: core, size: const Size(390, 844));
    await t.pump();
    // The second row, then its first button: the mouse goes up until the next press.
    await t.pump(const Duration(milliseconds: 1250));
    await t.sendKeyEvent(LogicalKeyboardKey.space);
    await t.pump();
    await t.sendKeyEvent(LogicalKeyboardKey.space);
    await t.pump(const Duration(milliseconds: 500));
    expect(find.text('Press to stop'), findsOneWidget);
    final up = core.recordedInputs.whereType<m.MoveInput>();
    expect(up.length, greaterThan(20));
    expect(up.every((e) => e.dy < 0 && e.dx == 0), isTrue);
    await t.tap(find.text('Stop'));
    await t.pump();
    final n = core.recordedInputs.length;
    await t.pump(const Duration(milliseconds: 300));
    expect(core.recordedInputs, hasLength(n));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('two switches write a word', (t) async {
    final core = _core();
    await core.run(
      const SaveSettings({
        'role.access': {'switches': 2},
      }),
    );
    await pumpScreen(t, const SwitchesScreen(), core: core, size: const Size(390, 844));
    await t.pump();
    Future<void> next([int n = 1]) async {
      for (var i = 0; i < n; i++) {
        await t.sendKeyEvent(LogicalKeyboardKey.space);
        await t.pump(const Duration(milliseconds: 200));
      }
    }

    Future<void> choose() async {
      await t.sendKeyEvent(LogicalKeyboardKey.enter);
      await t.pump(const Duration(milliseconds: 200));
    }

    await choose();
    await next(2);
    await choose();
    expect(find.text('a'), findsOneWidget);
    // "h" is the second of the second row, "i" the third.
    for (final n in [1, 2]) {
      await next();
      await choose();
      await next(n);
      await choose();
    }
    expect(core.recordedInputs.whereType<m.TextInput>().map((e) => e.s).join(), 'hi');
    expect(find.text('hi'), findsOneWidget);
    await t.pump(const Duration(seconds: 5));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('one hand: everything is in the lower corner', (t) async {
    final went = <String>[];
    await pumpScreen(
      t,
      OneHand(
        side: 'left',
        onSide: went.add,
        child: const YfPage(title: 'A page', children: [Text('Something')]),
      ),
      size: const Size(390, 844),
    );
    final page = t.getRect(find.byType(YfPage));
    expect(page.left, 0);
    expect(page.top, greaterThan(240));
    expect(page.width, inInclusiveRange(320, 340));
    await t.tap(find.byIcon(Ph.arrowRight));
    await t.tap(find.byIcon(Ph.arrowsOut));
    expect(went, ['right', '']);
  });

  testWidgets('it fits a small phone with large text', (t) async {
    for (final page in const [AccessScreen(), SwitchesScreen()]) {
      final core = _core();
      await core.run(StartRole(core.now.me.id, RoleId.access, const {'head': true, 'voice': true}));
      await pumpScreen(t, page, core: core, size: const Size(320, 640), text: 1.6);
      await t.pump();
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    }
  });

  testWidgets('shots', (t) async {
    final core = _core();
    await core.run(const SaveSettings({'steady': true, 'one_hand': 'right'}));
    await shoot(t, 'access', const AccessScreen(), core: core, size: const Size(390, 1056));
    await core.run(StartRole(core.now.me.id, RoleId.access, const {'head': true, 'voice': true}));
    await shoot(t, 'access-on', const AccessScreen(), core: core, size: const Size(390, 1400));
    await shoot(
      t,
      'access-switch',
      const SwitchesScreen(),
      core: core,
      size: const Size(390, 844),
      darkOnly: true,
    );
    await t.pumpWidget(const SizedBox());
  });
}

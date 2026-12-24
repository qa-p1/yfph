import 'dart:io';
import 'dart:math' as math;

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/air_mouse.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/jog_wheel.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/shortcuts.dart';
import 'package:yfph/ui/shortcut_parts.dart';
import 'package:yfph/core/pad/layout.dart';
import 'package:yfph/core/pad/tilt.dart';
import 'package:yfph/media/pad_sender.dart';
import 'package:yfph/phone/gamepad/gamepad_screen.dart';
import 'package:yfph/phone/jog/jog_screen.dart';
import 'package:yfph/phone/layouts/layouts_screen.dart';
import 'package:yfph/phone/party/party_screen.dart';
import 'package:yfph/phone/stats/is_it_you.dart';
import 'package:yfph/phone/stats/stats_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

ShortcutBook _book() => ShortcutBook.parse(File('assets/shortcuts.json').readAsStringSync());

void main() {
  test('G1 PadState encodes/decodes 18-byte datagram and applies 8% dead zone', () {
    const s = PadState(
      buttons: PadButtons.a | PadButtons.rb,
      lx: 20000,
      ly: 0,
      rx: 1500, // inside 8% dead zone
      ry: 1000,
      rt: 240,
    );
    final dz = s.withDeadZone();
    expect(dz.rx, 0);
    expect(dz.ry, 0);
    expect(dz.lx, greaterThan(0));

    final bytes = s.encodePacket(99);
    final decoded = PadState.decodePacket(bytes)!;
    expect(decoded.$1, 99);
    expect(decoded.$2.buttons, PadButtons.a | PadButtons.rb);
    expect(decoded.$2.rt, 240);
  });

  test('G2 all 6 built-in JSON layouts fit 568x320 to 1024x768 without overlap + QR + Tilt', () {
    final files = Directory('assets/layouts')
        .listSync()
        .whereType<File>()
        .where((f) => f.path.endsWith('.json'))
        .toList();
    expect(files.length, 6);

    const sizes = [Size(568, 320), Size(667, 375), Size(844, 390), Size(1024, 768)];
    for (final file in files) {
      final map = jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
      final layout = PadLayout.fromJson(map);
      for (final size in sizes) {
        expect(
          layout.fitsWithoutOverlap(size),
          isTrue,
          reason: '${layout.id} overlapped at ${size.width}x${size.height}',
        );
      }

      // QR round-trip gives identical layout
      final qr = layout.toQrPayload();
      final (decoded, err) = PadLayout.fromQrPayload(qr);
      expect(err, isNull);
      expect(decoded!.id, layout.id);
      expect(decoded.parts.length, layout.parts.length);
    }

    // Broken QR returns plain AppFailure
    final (bad, badErr) = PadLayout.fromQrPayload('not-a-layout');
    expect(bad, isNull);
    expect(badErr, isNotNull);
    expect(badErr!.code, FailureCode.notOurs);

    // Grid snapping enforces 8 px grid & 44 px minimum
    final snapped = PadLayout.snapToGrid(const Rect.fromLTWH(13, 19, 20, 30), const Size(800, 400));
    expect(snapped.left % 8, 0);
    expect(snapped.top % 8, 0);
    expect(snapped.width, greaterThanOrEqualTo(44));
    expect(snapped.height, greaterThanOrEqualTo(44));

    // Tilt steering: 0 in resting hold, +/-1 at chosen angle (45 deg)
    final tilt = Tilt(maxSteerDegrees: 45);
    expect(tilt.steer(const AccelReading(9.81, 0, 0)), 0.0);
    final at45 = 9.81 * math.sin(math.pi / 4);
    expect(tilt.steer(AccelReading(at45, at45, 0)), closeTo(1.0, 0.01));
    expect(tilt.steer(AccelReading(at45, -at45, 0)), closeTo(-1.0, 0.01));
  });

  test('G3 AirMouse filters <0.5 deg/s hand shake and stops after 300 ms of stillness', () {
    final am = AirMouse();
    // Tiny tremor under 0.5 deg/s -> zero delta
    expect(am.feed(yawDegPerSec: 0.3, pitchDegPerSec: -0.4, at: Duration.zero), Offset.zero);
    // Real move -> non-zero delta and active
    final delta = am.feed(
      yawDegPerSec: 25,
      pitchDegPerSec: 10,
      at: const Duration(milliseconds: 50),
    );
    expect(delta.dx, greaterThan(0));
    expect(am.isStopped, isFalse);
    // Still for 300 ms -> stopped
    am.feed(yawDegPerSec: 0.1, pitchDegPerSec: 0.0, at: const Duration(milliseconds: 100));
    expect(am.isStopped, isFalse);
    am.feed(yawDegPerSec: 0.0, pitchDegPerSec: 0.0, at: const Duration(milliseconds: 400));
    expect(am.isStopped, isTrue);
  });

  test('K3 JogWheelMath ticks every 15 degrees and accelerates faster turns', () {
    final jog = JogWheelMath();
    expect(jog.feed(deltaDegrees: 10, dt: const Duration(milliseconds: 100)), 0);
    // Crossing 15 deg slowly -> 1 frame
    expect(jog.feed(deltaDegrees: 6, dt: const Duration(milliseconds: 100)), 1);
    // Fast flick (30 deg in 50 ms = 600 deg/s) -> 2 ticks * 4x = 8 frames!
    final fast = jog.feed(deltaDegrees: 30, dt: const Duration(milliseconds: 50));
    expect(fast, greaterThan(2));
  });

  testWidgets('Group G & K screens render cleanly at 320px/1.6x, hide missing GPU, cancel power', (
    t,
  ) async {
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const GamepadScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Gamepad'), findsOneWidget);

    await pumpScreen(
      t,
      const GamepadScreen(layoutId: 'wheel'),
      core: core,
      size: const Size(320, 568),
      text: 1.6,
    );
    expect(find.text('Steering wheel'), findsOneWidget);

    await pumpScreen(t, const LayoutsScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Game layouts'), findsOneWidget);

    await pumpScreen(t, const PartyScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Party mode'), findsOneWidget);

    await pumpScreen(t, const JogScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Jog wheel'), findsOneWidget);

    // Stats: what a computer cannot measure is left out; Restart can be cancelled.
    core.answers['stats'] = (_) => const {'cpu': 12, 'memory': 40, 'net_mb_s': 1};
    core.answers['power'] = (_) => const {'do': 'restart', 'in': 9};
    await pumpScreen(t, const StatsScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Processor'), findsOneWidget);
    expect(find.text('Graphics'), findsNothing);
    await t.scrollUntilVisible(find.text('Cancel'), 120, scrollable: find.byType(Scrollable).first);
    expect(find.text('Restarts in 9 s'), findsOneWidget);
    await t.tap(find.text('Cancel'));
    await t.pump();
    expect(core.recordedCommands.whereType<Tell>().map((c) => c.topic), contains('power.cancel'));
  });

  testWidgets('unlocking needs a fingerprint, and a computer that allows it', (t) async {
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    addTearDown(core.dispose);
    var mine = false;
    final over = [isItYouProvider.overrideWithValue((_) async => mine)];
    List<Object?> asked() => [
      for (final c in core.recordedCommands.whereType<Tell>())
        if (c.topic == 'power.do') c.v['do'],
    ];
    Future<void> tap() async {
      final it = find.text('Unlock');
      await t.scrollUntilVisible(it, 120, scrollable: find.byType(Scrollable).first);
      await t.ensureVisible(it);
      await t.pump();
      await t.tap(it);
      await t.pump(const Duration(milliseconds: 100));
    }

    await pumpScreen(t, const StatsScreen(), core: core, overrides: over);
    expect(find.text('Unlock', skipOffstage: false), findsNothing);

    core.answers['power'] = (_) => const {'unlock': true};
    await pumpScreen(t, const StatsScreen(), core: core, overrides: over);
    await tap();
    expect(asked(), isEmpty);
    expect(find.text('This needs your fingerprint or face.'), findsOneWidget);
    mine = true;
    await tap();
    expect(asked(), ['unlock']);
  });

  testWidgets('the jog wheel presses the keys of the editor in front', (t) async {
    final base = FakeCore.connected();
    final core = FakeCore(
      start: base.copyWith(
        computer: const ComputerInfo(frontApp: 'resolve.exe', frontAppName: 'DaVinci Resolve'),
      ),
      delay: Duration.zero,
    );
    addTearDown(core.dispose);
    final over = [shortcutBookProvider.overrideWith((_) => _book())];
    await pumpScreen(t, const JogScreen(), core: core, overrides: over);
    await t.pump();
    expect(find.textContaining('to the front'), findsNothing);
    List<List<int>> pressed() => [
      for (final e in core.recordedInputs)
        if (e is ComboInput) e.codes,
    ];
    final dial = t.getRect(find.byKey(const ValueKey('jog_wheel')));
    Future<void> turn(double from, double to) async {
      Offset at(double deg) => dial.center + Offset.fromDirection(deg * math.pi / 180, 110);
      final g = await t.startGesture(at(from));
      await g.moveTo(at(from + (to > from ? 12 : -12)));
      await g.moveTo(at((from + to) / 2));
      await g.moveTo(at(to));
      await g.up();
      await t.pump();
    }

    await turn(0, 60);
    expect(pressed(), isNotEmpty);
    expect(pressed().every((c) => c.length == 1 && c.single == 79), isTrue);
    expect(find.textContaining('frames'), findsOneWidget);

    core.recordedInputs.clear();
    await t.tap(find.text('Shuttle'));
    await t.pump();
    await turn(0, 110);
    // From standing: a stop, forward twice, and a stop when the finger leaves.
    expect(pressed().first, [14]);
    expect(pressed().last, [14]);
    expect(pressed().where((c) => c.single == 15).length, inInclusiveRange(1, 3));

    core.recordedInputs.clear();
    await t.ensureVisible(find.text('Mark in'));
    await t.tap(find.text('Mark in'));
    expect(pressed(), [
      [12],
    ]);
  });

  testWidgets('Group G & K screens generate prototype comparison shots', (t) async {
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    addTearDown(core.dispose);

    await shoot(
      t,
      'Gamepad',
      const GamepadScreen(),
      core: core,
      darkOnly: true,
      size: const Size(844, 390),
    );
    await shoot(
      t,
      'Wheel',
      const GamepadScreen(layoutId: 'wheel'),
      core: core,
      darkOnly: true,
      size: const Size(844, 390),
    );
    await shoot(t, 'Layouts', const LayoutsScreen(), core: core, darkOnly: true);
    await shoot(t, 'Party', const PartyScreen(), core: core, darkOnly: true);
    await shoot(
      t,
      'Jog',
      const JogScreen(),
      core: core,
      darkOnly: true,
      overrides: [shortcutBookProvider.overrideWith((_) => _book())],
    );
    await shoot(t, 'Stats', const StatsScreen(), core: core, darkOnly: true);
  });
}

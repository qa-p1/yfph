import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/phone/pads/pads_screen.dart';
import 'package:yfph/phone/pads/piano.dart';
import 'package:yfph/phone/pads/touch_force.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core() => FakeCore(start: FakeCore.connected(), delay: Duration.zero);

List<Map<String, Object?>> _told(FakeCore c, String topic) => [
  for (final t in c.recordedCommands.whereType<Tell>())
    if (t.topic == topic) t.v,
];

void main() {
  test('force comes from the phone, or from how large the finger is', () {
    PointerDownEvent size(double r) => PointerDownEvent(radiusMajor: r);
    final f = TouchForce();
    expect(f.of(size(0)), .85);
    expect(f.of(size(10)), .85);
    expect(f.of(size(20)), 1);
    expect(f.of(size(10)), closeTo(.4, .01));
    expect(f.of(size(15)), closeTo(.7, .01));
    final hard = const PointerDownEvent(pressure: 6, pressureMax: 6.6);
    final soft = const PointerDownEvent(pressure: .5, pressureMax: 6.6);
    expect(TouchForce().of(hard), 1);
    expect(TouchForce().of(soft), lessThan(.5));
  });

  testWidgets('many fingers play at once, and each pad is let go', (t) async {
    final core = _core();
    await pumpScreen(t, const PadsScreen(), core: core, size: const Size(390, 900));
    await t.pump();
    final a = await t.startGesture(t.getCenter(find.text('Kick')), pointer: 1);
    final b = await t.startGesture(t.getCenter(find.text('Bass G')), pointer: 2);
    // A slip of the finger does not scroll the page away.
    await a.moveBy(const Offset(0, -60));
    await t.pump();
    await a.up();
    await b.up();
    final hits = _told(core, 'pads.hit');
    expect([for (final h in hits) h['pad']], [0, 10, 0, 10]);
    expect([for (final h in hits) h['v'] != 0], [true, true, false, false]);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a finger slides over the piano', (t) async {
    final played = <(int, bool)>[];
    await t.pumpWidget(
      MaterialApp(
        theme: yfTheme(YfBrand.yfph.dark),
        home: Align(
          alignment: Alignment.topLeft,
          child: SizedBox(
            width: 350,
            child: Piano(
              from: 60,
              whites: 7,
              steps: const {0, 2, 3},
              onPlay: (n, v) => played.add((n, v > 0)),
            ),
          ),
        ),
      ),
    );
    final f = await t.startGesture(const Offset(25, 200));
    await f.moveTo(const Offset(75, 200));
    // Up to the black key between C and D.
    await f.moveTo(const Offset(50, 40));
    await f.up();
    expect(played, [(60, true), (60, false), (62, true), (62, false), (61, true), (61, false)]);
  });

  testWidgets('decks, scale, recording and where it plays', (t) async {
    final core = _core();
    await pumpScreen(t, const PadsScreen(), core: core, size: const Size(390, 1500));
    await t.pump();
    await t.tap(find.text('C minor').last);
    await t.pumpAndSettle();
    await t.tap(find.text('Dorian'));
    expect(_told(core, 'pads.set').last, {'scale': 'dorian'});
    await t.tapAt(const Offset(10, 10));
    await t.pumpAndSettle();
    await t.tap(find.text('MIDI to Desk PC'));
    await t.pumpAndSettle();
    await t.tap(find.text('Studio synth'));
    expect(_told(core, 'pads.set').last, {'port': 'Studio synth'});
    await t.tapAt(const Offset(10, 10));
    await t.pumpAndSettle();
    await t.tap(find.text('DJ'));
    await t.pump(const Duration(milliseconds: 400));
    await t.tap(find.text('Pause'));
    expect(_told(core, 'pads.deck').last, {'deck': 0, 'do': 'pause'});
    await t.tap(find.byIcon(Ph.musicNotesPlus).last);
    await t.pump(const Duration(milliseconds: 400));
    await t.pump(const Duration(milliseconds: 400));
    await t.tap(find.text('Night drive'));
    await t.pump(const Duration(milliseconds: 400));
    final load = _told(core, 'pads.load').last;
    expect((load['deck'], load['id']), (1, '2'));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('fits a small phone with large text', (t) async {
    for (final tab in ['Pads', 'Piano', 'DJ']) {
      await pumpScreen(t, const PadsScreen(), core: _core(), size: const Size(320, 700), text: 1.6);
      await t.pump();
      await t.tap(find.text(tab));
      await t.pump(const Duration(milliseconds: 400));
      expect(t.takeException(), isNull, reason: tab);
      await t.pumpWidget(const SizedBox());
    }
  });

  testWidgets('without a computer it says so', (t) async {
    await pumpScreen(
      t,
      const PadsScreen(),
      core: FakeCore(start: FakeCore.empty(), delay: Duration.zero),
    );
    expect(find.text('No computer connected'), findsOneWidget);
  });

  testWidgets('shots', (t) async {
    for (final tab in ['Pads', 'Piano', 'DJ']) {
      final core = _core();
      await core.run(SaveSettings({'pads.tab': tab.toLowerCase()}));
      await shoot(t, 'Pads_$tab', const PadsScreen(), core: core, darkOnly: true);
    }
  });
}

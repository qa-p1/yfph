import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/deck_change.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/deck/deck_edit_screen.dart';
import 'package:yfph/phone/deck/deck_screen.dart';
import 'package:yfph/ui/icon_picker.dart';
import 'package:yfph/ui/steps.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core() {
  final s = FakeCore.connected();
  final pc = s.computer ?? const ComputerInfo();
  return FakeCore(
    start: s.copyWith(
      computer: pc.copyWith(frontApp: 'obs', frontAppName: 'OBS Studio'),
    ),
    delay: Duration.zero,
  );
}

Iterable<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((t) => t.topic == topic);

void main() {
  test('icons are found by what people type', () {
    expect(searchIcons('rocket launch').first, 'rocketLaunch');
    expect(searchIcons('mic'), contains('microphone'));
    expect(searchIcons('webcam').take(12), contains('videoCamera'));
    expect(searchIcons('star').first, 'star');
    expect(searchIcons('qqqq'), isEmpty);
    expect(iconWords('rocketLaunch'), 'rocket launch');
  });

  test('steps read like sentences', () {
    String text(String kind, [Map<String, Object?> a = const {}]) => stepText(
      DeckStep(kind: kind, args: a),
      computer: DeviceKind.windows,
    );
    expect(
      text('keys', {
        'codes': [224, 225, 29],
      }),
      'Press Ctrl + Shift + Z',
    );
    expect(text('app', {'name': 'OBS'}), 'Open OBS');
    expect(text('website', {'url': 'https://www.example.com/a'}), 'Open example.com/a');
    expect(text('wait', {'ms': 3000}), 'Wait 3 seconds');
    expect(text('wait', {'ms': 1000}), 'Wait 1 second');
    expect(text('volume', {'by': -.05}), 'Quieter by 5%');
    expect(text('volume', {'to': .5}), 'Volume to 50%');
    expect(text('file', {'path': r'C:\Music\song.mp3'}), 'Open song.mp3');
    expect(text('obs', {'do': 'start_stream'}), 'Start streaming');
    expect(text('yfph', {'do': 'preset', 'name': 'Meeting'}), 'Start Meeting');
    for (final (kind, _, _) in stepKinds) {
      expect(text(kind), isNotEmpty);
    }
  });

  testWidgets('a picture becomes small and square', (t) async {
    await t.runAsync(() async {
      final rec = ui.PictureRecorder();
      Canvas(rec).drawRect(const Rect.fromLTWH(0, 0, 400, 200), Paint());
      final img = await rec.endRecording().toImage(400, 200);
      final png = await img.toByteData(format: ui.ImageByteFormat.png);
      final small = await squarePicture(Uint8List.sublistView(png!));
      final codec = await ui.instantiateImageCodec(small);
      final got = (await codec.getNextFrame()).image;
      expect((got.width, got.height), (144, 144));
    });
  });

  testWidgets('buttons run, show their state and say what went wrong', (t) async {
    final core = _core();
    await pumpScreen(t, const DeckScreen(), core: core);
    await t.pump();
    expect(find.text('2:14'), findsOneWidget);
    expect(find.text('CPU 31%, GPU 58%, 62°'), findsOneWidget);
    await t.tap(find.text('Break'));
    await t.pump();
    expect(_told(core, 'deck.do').single.v['id'], 'break');
    core.answers['deck.do'] = (_) =>
        throw const AppFailure(FailureCode.refused, 'OBS is not open.');
    await t.pump(const Duration(seconds: 1));
    await t.tap(find.text('Live'));
    await t.pump();
    await t.pump(const Duration(milliseconds: 100));
    expect(find.text('OBS is not open.'), findsOneWidget);
    // The volume slides under the finger.
    await t.drag(find.text('Volume'), const Offset(0, -60));
    await t.pump(const Duration(seconds: 1));
    expect(_told(core, 'mixer.all').last.v['volume'], greaterThan(.7));
    // A folder opens and closes.
    await t.tap(find.text('Work folder'));
    await t.pump();
    expect(find.text('Notes'), findsOneWidget);
    await t.tap(find.textContaining('Back to'));
    await t.pump();
    expect(find.text('Notes'), findsNothing);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('it follows the app in front of the computer', (t) async {
    final core = _core();
    await pumpScreen(t, const DeckScreen(), core: core);
    await t.pump();
    expect(find.text('Live'), findsOneWidget);
    core.emitState(
      core.now.copyWith(
        computer: (core.now.computer ?? const ComputerInfo()).copyWith(
          frontApp: 'zoom.us',
          frontAppName: 'Zoom',
        ),
      ),
    );
    await t.pump();
    await t.pump();
    expect(find.text('Live'), findsNothing);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('dragging moves a button', (t) async {
    final core = _core();
    await pumpScreen(t, const DeckScreen(), core: core);
    await t.pump();
    await t.tap(find.bySemanticsLabel('Change the deck'));
    await t.pump();
    final from = t.getCenter(find.text('Live'));
    final to = t.getRect(find.text('Break'));
    final g = await t.startGesture(from);
    await t.pump(const Duration(milliseconds: 700));
    await g.moveTo(to.center + const Offset(30, 0));
    await t.pump();
    await g.moveTo(to.center + const Offset(32, 0));
    await t.pump();
    await g.up();
    await t.pump();
    final deck = core.recordedCommands.whereType<SaveDeck>().last.deck;
    expect(deck.pages.first.buttons.indexWhere((b) => b.id == 'live'), greaterThan(1));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a new button gets a step, a look and a place', (t) async {
    final core = _core();
    final deck = core.now.deck;
    await pumpScreen(
      t,
      DeckEditScreen(buttonId: 'new', page: deck.pages.first.id),
      core: core,
      size: const Size(390, 1200),
    );
    await t.pump();
    await t.tap(find.text('Add a step'));
    await t.pumpAndSettle();
    await t.tap(find.text('Open an app'));
    await t.pumpAndSettle();
    await t.tap(find.text('Firefox'));
    await t.pumpAndSettle();
    expect(find.text('1  Open Firefox'), findsOneWidget);
    await t.tap(find.text('Add a step'));
    await t.pumpAndSettle();
    await t.scrollUntilVisible(
      find.text('Something in OBS'),
      80,
      scrollable: find.byType(Scrollable).last,
    );
    await t.tap(find.text('Something in OBS'));
    await t.pumpAndSettle();
    await t.scrollUntilVisible(
      find.text('Scene Game'),
      80,
      scrollable: find.byType(Scrollable).last,
    );
    await t.tap(find.text('Scene Game'));
    await t.pumpAndSettle();
    await t.tap(find.text('Second state'));
    await t.pump();
    expect(find.text('While it is on'), findsOneWidget);
    await t.tap(find.text('Save button'));
    await t.pump();
    final saved = core.recordedCommands.whereType<SaveDeck>().last.deck;
    final b = saved.pages.first.buttons.last;
    expect(b.label, 'Firefox');
    expect([for (final s in b.tap) s.kind], ['app', 'obs']);
    expect(b.tap.last.args, {'do': 'scene', 'name': 'Game'});
    expect(b.alt, isNotNull);
    expect(saved.button('live'), isNotNull);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('both look like their pictures and fit small screens', (t) async {
    await shoot(
      t,
      'Deck',
      const DeckScreen(),
      core: _core(),
      size: const Size(390, 900),
      darkOnly: true,
    );
    await t.pumpWidget(const SizedBox());
    await shoot(
      t,
      'DeckEdit',
      const DeckEditScreen(buttonId: 'live'),
      core: _core(),
      size: const Size(390, 1160),
      darkOnly: true,
    );
    await t.pumpWidget(const SizedBox());
    for (final page in const [DeckScreen(), DeckEditScreen(buttonId: 'live')]) {
      await pumpScreen(t, page, core: _core(), size: const Size(320, 640), text: 1.6);
      await t.pump();
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    }
  });
}

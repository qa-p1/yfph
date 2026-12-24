import 'package:flutter/services.dart' hide TextInput;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/air_mouse.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/phone/slides/slides_screen.dart';
import 'package:yfph/phone/slides/talk_timer.dart';
import 'package:yfph/phone/touchpad/touchpad_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

const _channel = MethodChannel('test/phone');
const _events = EventChannel('test/phone/events');

class _Phone {
  _Phone(WidgetTester t) {
    t.binding.defaultBinaryMessenger
      ..setMockMethodCallHandler(_channel, (call) async {
        calls.add((call.method, call.arguments));
        return null;
      })
      ..setMockStreamHandler(
        _events,
        MockStreamHandler.inline(
          onListen: (_, sink) {
            _sink = sink;
          },
        ),
      );
    system.listen();
  }

  final calls = <(String, Object?)>[];
  late MockStreamHandlerEventSink _sink;
  final system = PhoneSystem(methods: _channel, events: _events);
  void key(String what) => _sink.success({'k': 'volume', 'v': what});
}

List<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((x) => x.topic == topic).toList();

List<int> _pressed(FakeCore c) => [
  for (final e in c.recordedInputs)
    if (e is ComboInput) ...e.codes,
];

void main() {
  FakeCore make() {
    final core = FakeCore(delay: Duration.zero);
    addTearDown(core.dispose);
    return core;
  }

  testWidgets('next and back, by button and by volume key, and holding points', (t) async {
    final core = make();
    final phone = _Phone(t);
    final timer = TalkTimer(system: phone.system);
    addTearDown(timer.dispose);
    await pumpScreen(
      t,
      SlidesScreen(timer: timer, system: phone.system),
      core: core,
      size: const Size(320, 1700),
      text: 1.6,
    );
    await t.pump();
    expect(t.takeException(), isNull);
    expect(find.text('Slide 7 of 24'), findsOneWidget);
    expect(phone.calls.first, ('volume_keys', true));

    await t.tap(find.text('Next'));
    await t.tap(find.bySemanticsLabel('Back'));
    expect(_pressed(core), [0x4F, 0x50]);

    core.recordedInputs.clear();
    phone.key('down');
    await t.pump(const Duration(milliseconds: 50));
    phone.key('let');
    await t.pump();
    phone.key('up');
    await t.pump(const Duration(milliseconds: 50));
    phone.key('let');
    await t.pump();
    expect(_pressed(core), [0x4F, 0x50]);
    expect(_told(core, 'slides.point'), isEmpty);

    phone.key('down');
    await t.pump(const Duration(milliseconds: 400));
    expect(_told(core, 'slides.point').single.v, {'kind': 'laser', 'x': 0.5, 'y': 0.5});
    phone.key('let');
    await t.pump();
    expect(_told(core, 'slides.hide'), hasLength(1));
    expect(_pressed(core), hasLength(2), reason: 'a long press does not turn the slide');

    await t.tap(find.text('Black screen'));
    expect(_pressed(core).last, 0x05);
    await t.pumpWidget(const SizedBox());
    expect(phone.calls.last, ('volume_keys', false));
    expect(timer.running, isTrue, reason: 'the clock goes on');
  });

  testWidgets('a finger on the slide points and draws', (t) async {
    final core = make();
    final phone = _Phone(t);
    final timer = TalkTimer(system: phone.system);
    addTearDown(timer.dispose);
    await pumpScreen(
      t,
      SlidesScreen(timer: timer, system: phone.system),
      core: core,
      size: const Size(390, 1300),
    );
    await t.pump();
    final slide = t.getRect(find.bySemanticsLabel(RegExp('^The slide')));
    await t.tap(find.text('Spotlight'));
    await t.pump();
    await t.tapAt(slide.center);
    await t.pump();
    final spot = _told(core, 'slides.point').single.v;
    expect(spot['kind'], 'spotlight');
    expect(spot['x'], closeTo(0.5, 0.01));

    await t.tap(find.text('Draw'));
    await t.pump();
    final g = await t.startGesture(slide.centerLeft + const Offset(10, 0));
    await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 25)));
    await g.moveTo(slide.center);
    await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 25)));
    await g.moveTo(slide.centerRight - const Offset(10, 0));
    await g.up();
    final ink = _told(core, 'slides.ink').map((x) => x.v['new']).toList();
    expect(ink.first, isTrue);
    expect(ink.skip(1), everyElement(isFalse));
    expect(ink.length, greaterThan(1));
    await t.tap(find.text('Wipe the lines'));
    expect(_told(core, 'slides.clear'), hasLength(1));

    // A desktop without a pointer says so instead.
    core.say('slides', {'points': false, 'screens': <Object?>[]});
    await t.pump();
    expect(find.text('Laser'), findsNothing);
    expect(find.textContaining('there is no pointer'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the clock buzzes once, five minutes before the end', (t) async {
    final phone = _Phone(t);
    final timer = TalkTimer(system: phone.system)..set(length: const Duration(minutes: 20));
    addTearDown(timer.dispose);
    timer.pretend(const Duration(minutes: 14, seconds: 59));
    expect(phone.calls, isEmpty);
    timer
      ..pretend(const Duration(minutes: 15))
      ..pretend(const Duration(minutes: 15, seconds: 1));
    await t.pump(const Duration(seconds: 3));
    expect(phone.calls.where((c) => c.$1 == 'vibrate'), hasLength(6));
    expect(TalkTimer.clock(const Duration(hours: 1, minutes: 2, seconds: 3)), '1:02:03');
  });

  test('pointing works however the phone is held', () {
    const s = 0.1;
    // Flat on the hand: turning left is around its back.
    expect(pointed(turn: (0, 0, 1), gravity: (0, 0, 9.8), seconds: s).dx, closeTo(-0.1, 1e-6));
    // Upright: the same turn is around its long side.
    expect(pointed(turn: (0, 1, 0), gravity: (0, 9.8, 0), seconds: s).dx, closeTo(-0.1, 1e-6));
    expect(pointed(turn: (1, 0, 0), gravity: (0, 0, 9.8), seconds: s), const Offset(0, -0.1));
    expect(pointed(turn: (0.005, 0, 0.005), gravity: (0, 0, 9.8), seconds: s), Offset.zero);
  });

  testWidgets('the laser of the touchpad shines while it is held', (t) async {
    const sensors = 'dev.fluttercommunity.plus/sensors';
    final bus = t.binding.defaultBinaryMessenger
      ..setMockMethodCallHandler(const MethodChannel('$sensors/method'), (_) async => null);
    for (final what in const ['accelerometer', 'gyroscope']) {
      bus.setMockStreamHandler(
        EventChannel('$sensors/$what'),
        MockStreamHandler.inline(onListen: (_, _) {}),
      );
    }
    final core = make();
    await pumpScreen(t, const TouchpadScreen(), core: core, size: const Size(390, 1000));
    await t.tap(find.text('Laser'));
    await t.pump();
    final g = await t.startGesture(t.getCenter(find.text('Hold to shine laser')));
    expect(_told(core, 'slides.point').single.v['x'], 0.5);
    await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 25)));
    await g.moveBy(const Offset(100, 0));
    expect(_told(core, 'slides.point').last.v['x'], closeTo(0.75, 0.001));
    expect(_told(core, 'slides.hide'), isEmpty);
    await g.up();
    expect(_told(core, 'slides.hide'), hasLength(1));
    expect(core.recordedInputs, isEmpty, reason: 'the mouse stays where it is');

    await t.tap(find.bySemanticsLabel('Play or pause'));
    expect(core.recordedInputs.whereType<MediaInput>().single.k, MediaKey.play);
  });

  testWidgets('picture', (t) async {
    final timer = TalkTimer(system: _Phone(t).system);
    addTearDown(timer.dispose);
    await shoot(
      t,
      'Slides',
      SlidesScreen(timer: timer),
      core: make(),
      size: const Size(390, 1240),
      darkOnly: true,
    );
    await t.pumpWidget(const SizedBox());
  });
}

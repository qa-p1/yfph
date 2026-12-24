import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/dictate_sender.dart';
import 'package:yfph/phone/dictate/dictate_screen.dart';
import 'package:yfph/phone/tv/tv_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([Map<String, Object?> patch = const {}]) {
  final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
  final was = core.answers['dictate']!;
  core.answers['dictate'] = (v) => {...?was(v), ...patch};
  return core;
}

List<Map<String, Object?>> _told(FakeCore c, String topic) => [
  for (final t in c.recordedCommands.whereType<Tell>())
    if (t.topic == topic) t.v,
];

Future<void> _on(FakeCore core, [Map<String, Object?> s = const {}]) =>
    core.run(StartRole(core.now.me.id, RoleId.dictate, s));

void main() {
  test('the mic is only used when the phone is heard', () {
    expect(DictateSender.usesPhone(const {}), isTrue);
    expect(DictateSender.usesPhone(const {'sound': 'phone'}), isTrue);
    expect(DictateSender.usesPhone(const {'sound': 'pc'}), isFalse);
  });

  testWidgets('it starts, says where it types, and stops', (t) async {
    final core = _core();
    await pumpScreen(t, const DictateScreen(), core: core, size: const Size(390, 920));
    await t.pump();
    expect(find.text('Gmail on ${core.now.devices.first.name}'), findsOneWidget);
    expect(find.text('Cursor found'), findsOneWidget);
    await t.tap(find.text('Start listening'));
    await t.pump();
    await t.pump(const Duration(milliseconds: 100));
    final start = core.recordedCommands.whereType<StartRole>().single;
    expect(
      (start.role, start.settings['mode'], start.settings['sound']),
      (RoleId.dictate, 'type', 'phone'),
    );
    expect(find.text('0:42'), findsOneWidget);
    await t.tap(find.text('Stop listening'));
    await t.pump();
    expect(core.recordedCommands.whereType<StopRole>(), isNotEmpty);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the first time it offers a download', (t) async {
    final core = _core({
      'on': false,
      'models': [
        {'id': 'quick', 'mb': 60, 'have': false, 'got': .4, 'getting': true, 'why': null},
        {'id': 'better', 'mb': 190, 'have': false, 'got': 0, 'getting': false, 'why': null},
      ],
    });
    await pumpScreen(t, const DictateScreen(), core: core, size: const Size(390, 920));
    await t.pump();
    expect(find.text('Start listening'), findsNothing);
    expect(find.text('40% of 60 MB'), findsOneWidget);
    await t.tap(find.text('Cancel'));
    await t.tap(find.text('Download'));
    await t.pump();
    expect(_told(core, 'dictate.cancel').single['what'], 'quick');
    expect(_told(core, 'dictate.get').single['what'], 'better');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('captions listen to the computer, and a translation is read aloud once', (t) async {
    final said = <Object?>[];
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('yfph/phone'), (
      c,
    ) async {
      if (c.method == 'voice.speak') said.add(c.arguments);
      return true;
    });
    final line = {'n': 1, 'text': 'Der Hund ist da.', 'also': 'The dog is here.', 'lang': 'de'};
    final core = _core({
      'lines': [line],
      'now': '',
    });
    await pumpScreen(t, const DictateScreen(), core: core, size: const Size(390, 1300));
    await t.pump();
    await t.tap(find.text('Captions'));
    await t.pump();
    expect(core.now.settings['role.dictate'], {'mode': 'captions', 'sound': 'pc'});
    expect(find.text('Show them on the PC'), findsOneWidget);
    await t.tap(find.text('Translate'));
    await t.pump();
    await t.tap(find.text('Say it out loud'));
    await t.pump();
    expect(find.text('The dog is here.'), findsOneWidget);
    expect(said, isEmpty, reason: 'it was there before');
    core.emitEvent(
      ToldEvent(
        topic: 'dictate',
        v: {
          ...core.answers['dictate']!(const {})!,
          'lines': [
            line,
            {'n': 2, 'text': 'Er schläft.', 'also': 'He sleeps.', 'lang': 'de'},
          ],
        },
      ),
    );
    await t.pump();
    await t.pump();
    expect(said, [
      {'text': 'He sleeps.', 'lang': 'en'},
    ]);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a missing translation can be downloaded', (t) async {
    final core = _core({
      'missing': ['de-en'],
      'pairs': [
        {'id': 'de-en', 'mb': 111, 'have': false, 'got': 0, 'getting': false, 'why': null},
      ],
    });
    await pumpScreen(t, const DictateScreen(), core: core, size: const Size(390, 1300));
    await t.pump();
    expect(find.text('German into English'), findsOneWidget);
    await t.tap(find.text('Download'));
    await t.pump();
    expect(_told(core, 'dictate.get').single['what'], 'de-en');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the mic of the TV remote writes on the TV', (t) async {
    final core = _core();
    await pumpScreen(t, const TvScreen(), core: core, size: const Size(390, 1000));
    await t.pump();
    await t.tap(find.byIcon(Ph.microphone));
    await t.pump();
    await t.pump(const Duration(milliseconds: 400));
    expect(core.recordedCommands.whereType<StartRole>().single.settings['mode'], 'tv');
    expect(find.text('Speak to the TV'), findsOneWidget);
    await t.tap(find.text('Done'));
    await t.pump();
    await t.pump(const Duration(milliseconds: 400));
    expect(core.recordedCommands.whereType<StopRole>().single.role, RoleId.dictate);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('pictures of the page', (t) async {
    final core = _core();
    await _on(core, const {'mode': 'type'});
    const size = Size(390, 912);
    await shoot(t, 'Dictate', const DictateScreen(), core: core, size: size, darkOnly: true);
    final setup = _core({
      'on': false,
      'models': [
        {'id': 'quick', 'mb': 60, 'have': false, 'got': .4, 'getting': true, 'why': null},
        {'id': 'better', 'mb': 190, 'have': false, 'got': 0, 'getting': false, 'why': null},
      ],
    });
    await shoot(t, 'Dictate_new', const DictateScreen(), core: setup, size: size, darkOnly: true);
    final tr = _core({
      'lines': [
        {
          'n': 1,
          'text': 'Der Hund ist im Garten.',
          'also': 'The dog is in the garden.',
          'lang': 'de',
        },
      ],
      'now': 'Und die Katze',
    });
    await _on(tr, const {'mode': 'translate'});
    const tall = Size(390, 1160);
    await shoot(t, 'Dictate_tr', const DictateScreen(), core: tr, size: tall, darkOnly: true);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('small screens and large letters', (t) async {
    for (final mode in ['type', 'captions', 'translate']) {
      final core = _core();
      await _on(core, {'mode': mode});
      await pumpScreen(t, const DictateScreen(), core: core, size: const Size(320, 640), text: 1.6);
      await t.pump();
      expect(t.takeException(), isNull, reason: mode);
      await t.drag(find.byType(Scrollable).first, const Offset(0, -900));
      await t.pump();
      expect(t.takeException(), isNull, reason: mode);
      await t.pumpWidget(const SizedBox());
    }
  });
}

import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/screens/pc_screens_screen.dart';
import 'package:yfph/phone/tv/arrows.dart';
import 'package:yfph/phone/tv/tv_screen.dart';
import 'package:yfph/ui/parts.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([Map<String, Object?> patch = const {}]) {
  final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
  if (patch.isNotEmpty) {
    final was = core.answers['tv']!;
    core.answers['tv'] = (v) => {...?was(v), ...patch};
  }
  return core;
}

List<Map<String, Object?>> _told(FakeCore c, String topic) => [
  for (final t in c.recordedCommands.whereType<Tell>())
    if (t.topic == topic) t.v,
];

void main() {
  testWidgets('arrows work, and a held one goes on', (t) async {
    final keys = <String>[];
    await t.pumpWidget(
      MaterialApp(
        theme: yfTheme(YfBrand.yfph.dark),
        home: Center(child: TvArrows(onKey: keys.add)),
      ),
    );
    await t.tap(find.text('OK'));
    await t.tap(find.byIcon(Ph.caretLeft));
    expect(keys, ['ok', 'left']);
    keys.clear();
    final f = await t.startGesture(t.getCenter(find.byIcon(Ph.caretDown)));
    await t.pump(const Duration(milliseconds: 460));
    await t.pump(const Duration(milliseconds: 330));
    await f.up();
    await t.pump(const Duration(seconds: 1));
    expect(keys, ['down', 'down', 'down']);
    // The corners are not part of the round pad.
    await t.tapAt(t.getTopLeft(find.byType(TvArrows)) + const Offset(6, 6));
    expect(keys.length, 3);
  });

  testWidgets('keys, volume, apps and text reach the TV', (t) async {
    final core = _core();
    await pumpScreen(t, const TvScreen(), core: core, size: const Size(390, 1100));
    await t.pump();
    await t.tap(find.byIcon(Ph.house));
    await t.tap(find.byIcon(Ph.power));
    await t.tap(find.byIcon(PhFill.playPause));
    await t.tap(find.text('Sport'));
    await t.pump();
    expect([for (final k in _told(core, 'tv.key')) k['k']], ['home', 'power', 'play']);
    expect(_told(core, 'tv.launch').single['id'], 'sport');
    await t.tap(find.byIcon(Ph.keyboard));
    await t.pumpAndSettle();
    await t.enterText(find.byType(TextField), 'cats');
    await t.tap(find.text('Send to the TV'));
    await t.pumpAndSettle();
    expect(_told(core, 'tv.text').single['s'], 'cats');
    await t.tapAt(const Offset(20, 20));
    await t.pumpAndSettle();
    await t.tap(find.text('Streaming stick'));
    await t.pump();
    expect(_told(core, 'tv.use').single['id'], 'stick');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a TV that is off says so and can be woken', (t) async {
    final core = _core({'state': 'off', 'why': null});
    await pumpScreen(t, const TvScreen(), core: core);
    await t.pump();
    expect(find.textContaining('does not answer'), findsOneWidget);
    expect(find.text('OK'), findsNothing);
    await t.tap(find.text('Turn it on'));
    await t.pump();
    expect(_told(core, 'tv.key').single['k'], 'power');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the code of the TV is typed', (t) async {
    final core = _core({'state': 'code'});
    await pumpScreen(t, const TvScreen(), core: core);
    await t.pump();
    await t.enterText(find.byType(TextField), '4F2A9C');
    await t.tap(find.text('Pair'));
    await t.pump();
    expect(_told(core, 'tv.code').single['code'], '4F2A9C');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('without a computer it says why', (t) async {
    await pumpScreen(
      t,
      const TvScreen(),
      core: FakeCore(start: FakeCore.empty(), delay: Duration.zero),
    );
    await t.pump();
    expect(find.text('Your computer finds the TV'), findsOneWidget);
  });

  test('a large file goes in parts that say where they belong', () async {
    final core = _core();
    final all = Uint8List.fromList([for (var i = 0; i < 130000; i++) i % 251]);
    Stream<Uint8List> pieces() async* {
      for (var i = 0; i < all.length; i += 7000) {
        yield Uint8List.sublistView(all, i, (i + 7000).clamp(0, all.length));
      }
    }

    final got = Uint8List(all.length);
    var done = 0.0;
    await sendStream(core, pieces(), all.length, onDone: (d) => done = d);
    for (final p in _told(core, 'file.part')) {
      final b = base64Decode(p['b64']! as String);
      got.setRange(p['at']! as int, (p['at']! as int) + b.length, b);
    }
    expect(got, all);
    expect(done, 1);
    await expectLater(
      sendStream(core, pieces(), all.length, goOn: () => false),
      throwsA(isA<Stopped>()),
    );
  });

  testWidgets('the phone screen goes to the TV only where a phone can send it', (t) async {
    final start = FakeCore.connected(meKind: DeviceKind.ios);
    final core = FakeCore(start: start, delay: Duration.zero);
    await pumpScreen(t, const TvScreen(), core: core, size: const Size(390, 1100));
    await t.pump();
    await t.tap(find.text('Put my phone on the TV'));
    await t.pumpAndSettle();
    expect(find.textContaining('does not let other apps send it'), findsOneWidget);
    await t.tap(find.text('The screen of this phone'));
    await t.pump();
    expect(_told(core, 'tv.show'), isEmpty);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('pictures of the page', (t) async {
    await shoot(
      t,
      'TV',
      const TvScreen(),
      core: _core(),
      size: const Size(390, 860),
      darkOnly: true,
    );
    await shoot(
      t,
      'TV_none',
      const TvScreen(),
      core: _core({'at': null, 'state': 'none'}),
      size: const Size(390, 860),
      darkOnly: true,
    );
    await shoot(
      t,
      'TV_code',
      const TvScreen(),
      core: _core({'state': 'code'}),
      size: const Size(390, 860),
      darkOnly: true,
    );
    await shoot(
      t,
      'TV_photo',
      const TvScreen(),
      core: _core({
        'exact': false,
        'showing': {'title': 'Beach', 'what': 'photo', 'plays': true},
      }),
      size: const Size(390, 1000),
      darkOnly: true,
    );
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('small screens and large letters', (t) async {
    await pumpScreen(t, const TvScreen(), core: _core(), size: const Size(320, 640), text: 1.6);
    await t.pump();
    expect(t.takeException(), isNull);
    await t.drag(find.byType(Scrollable).first, const Offset(0, -600));
    await t.pump();
    expect(t.takeException(), isNull);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the computer sends a screen to the TV', (t) async {
    final core = FakeCore(
      start: FakeCore.connected(meKind: DeviceKind.windows),
      delay: Duration.zero,
    );
    await pumpScreen(t, const PcScreensScreen(), core: core, size: const Size(1200, 1400));
    await t.pump();
    await t.ensureVisible(find.text('Send to a TV'));
    await t.tap(find.text('Send to a TV'));
    await t.pump();
    await t.pump(const Duration(milliseconds: 400));
    expect(find.text('Living room TV'), findsOneWidget);
    expect(find.text('Choose what to show'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });
}

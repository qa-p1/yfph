import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/code_meaning.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/pages.dart';
import 'package:yfph/phone/scan/page_outline.dart';
import 'package:yfph/phone/scan/scan_screen.dart';
import 'package:yfph/ui/qr_view.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([Map<String, Object?> settings = const {}]) {
  final c = FakeCore(start: FakeCore.connected(), delay: Duration.zero)
    ..run(StopRole('phone', RoleId.scan));
  if (settings.isNotEmpty) c.run(SaveSettings(settings));
  return c;
}

Future<void> _some(WidgetTester t, [int n = 12]) async {
  for (var i = 0; i < n; i++) {
    await t.pump(const Duration(milliseconds: 140));
  }
}

void main() {
  test('codes say what they are', () {
    void check(String raw, String title, String typed) {
      final m = CodeMeaning.of(raw);
      expect(m.title, title);
      expect(m.typed, typed, reason: title);
    }

    check('WIFI:S:Home 5G;T:WPA;P:se\\;cret\\:1;;', 'Wi-Fi “Home 5G”', 'se;cret:1');
    check('WIFI:T:nopass;S:Cafe;;', 'Wi-Fi “Cafe”', 'Cafe');
    check('https://example.com/a?b=1', 'Website example.com', 'https://example.com/a?b=1');
    check(
      'BEGIN:VCARD\r\nVERSION:3.0\r\nN:Meyer;Anna\r\nFN:Anna Meyer\r\nTEL;TYPE=cell:+49 1\r\nEND:VCARD',
      'Contact Anna Meyer',
      'Anna Meyer\n+49 1',
    );
    check('MECARD:N:Meyer,Anna;TEL:12;;', 'Contact Anna Meyer', 'Anna Meyer\n12');
    check('4006381333931', 'Product 4006381333931', '4006381333931');
    check('9783161484100', 'Book 9783161484100', '9783161484100');
    // Not a barcode: its last digit is wrong.
    check('4006381333932', 'Text “4006381333932”', '4006381333932');
    check('mailto:a@b.de?subject=x', 'Email a@b.de', 'a@b.de');
    check('BEGIN:VEVENT\nSUMMARY:Lunch\nEND:VEVENT', 'Event Lunch', 'Lunch');
    expect(CodeMeaning.of('https://a.de').link, 'https://a.de');
  });

  test('a page is taken once, when it lies still', () {
    final s = SteadyPage(looks: 3);
    final a = Uint8List.fromList(List.filled(400, 200));
    final hand = Uint8List.fromList(List.filled(400, 90));
    final b = Uint8List.fromList([for (var i = 0; i < 400; i++) i.isEven ? 220 : 120]);
    const at = [.1, .1, .9, .1, .9, .9, .1, .9];
    final moved = [for (final v in at) v * .9];
    int shots(List<List<Object>> looks) =>
        looks.where((l) => s.look(l[0] as List<double>, l[1] as Uint8List)).length;
    expect(
      shots([
        [moved, a],
        [at, a],
        [at, a],
        [at, a],
      ]),
      0,
      reason: 'it moved just now',
    );
    expect(
      shots([
        [at, a],
        [at, a],
        [at, a],
        [at, a],
        [at, a],
      ]),
      1,
    );
    // The next one, put on top by a hand.
    expect(
      shots([
        [at, hand],
        [at, b],
        [at, b],
        [at, b],
        [at, b],
        [at, b],
      ]),
      1,
    );
    expect(s.look(null, b), isFalse);
  });

  test('corners land where the picture is, also when it is cut off', () {
    final fit = CoverFit(const Size(1000, 2000), const Size(400, 400));
    // 400 by 800 is shown, 200 above and below are cut off.
    expect(fit.toBox(.5, .5), const Offset(200, 200));
    expect(fit.toBox(0, .25), const Offset(0, 0));
    expect(fit.toPicture(const Offset(400, 400)), const Offset(1, .75));
    expect(fit.toPicture(const Offset(400, 900)), const Offset(1, .75));
  });

  testWidgets('still pages are collected and become one file', (t) async {
    final core = _core();
    await pumpScreen(t, const ScanScreen(), core: core);
    await _some(t);
    expect(find.text('1 page'), findsOneWidget, reason: 'taken by itself');
    await t.tap(find.bySemanticsLabel('Take this page'));
    await _some(t, 2);
    expect(find.text('2 pages'), findsOneWidget);

    await t.tap(find.bySemanticsLabel('2 pages scanned'));
    await t.pumpAndSettle();
    expect(find.text('Page 2'), findsOneWidget);
    await t.tap(find.bySemanticsLabel('Remove page 1'));
    await t.pump();
    expect(find.text('Page 2'), findsNothing);
    await t.tapAt(const Offset(200, 30));
    await t.pumpAndSettle();

    await t.tap(find.text('Send to Desk PC'));
    await _some(t, 3);
    expect(find.textContaining('Saved in Documents/yfph on Desk PC'), findsOneWidget);
    final told = core.recordedCommands.whereType<Tell>().map((c) => c.topic).toList();
    expect(told, containsAllInOrder(['file.part', 'scan.save']));
    expect(told, isNot(contains('clip.text')));
    await t.tap(find.text('Open it on Desk PC'));
    await t.pump();
    expect(core.recordedCommands.whereType<Tell>().last.v['path'], '/scan.pdf');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('text goes to the clipboard of the computer, or to its cursor', (t) async {
    final core = _core({'scan.tab': 'text'});
    await pumpScreen(t, const ScanScreen(), core: core);
    await _some(t, 2);
    await t.tap(find.text('Send to Desk PC'));
    await _some(t, 2);
    expect(find.text('Copied. Paste it anywhere on Desk PC.'), findsOneWidget);
    expect(find.textContaining('Quarterly report'), findsOneWidget);
    Map<String, Object?> clip() =>
        core.recordedCommands.whereType<Tell>().lastWhere((c) => c.topic == 'clip.text').v;
    expect(clip()['paste'], false);
    await t.ensureVisible(find.text('Type it at the cursor'));
    await t.tap(find.text('Type it at the cursor'));
    await t.pump();
    await t.tap(find.text('Send to Desk PC'));
    await _some(t, 2);
    expect(clip()['paste'], true);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a code is explained first and typed on a tap', (t) async {
    final core = _core({'scan.tab': 'code'});
    late ValueChanged<String> found;
    await pumpScreen(
      t,
      const ScanScreen(),
      core: core,
      overrides: [
        qrViewProvider.overrideWithValue(({required onCode, onRefused, torch = false}) {
          found = onCode;
          return const SizedBox.expand();
        }),
      ],
    );
    await t.pump();
    found('WIFI:S:Home 5G;T:WPA;P:secret;;');
    await t.pump();
    expect(find.text('Found: Wi-Fi “Home 5G”'), findsOneWidget);
    expect(core.recordedInputs, isEmpty);
    await t.tap(find.text('Type the password on Desk PC'));
    await t.pump();
    expect((core.recordedInputs.single as TextInput).s, 'secret');

    found('https://example.com');
    await t.pump();
    await t.tap(find.text('Open it on Desk PC'));
    await t.pump();
    expect(core.recordedCommands.whereType<Tell>().last.topic, 'scan.link');

    await t.ensureVisible(find.text('Type every code by itself'));
    await t.tap(find.text('Type every code by itself'));
    await t.pump();
    found('4006381333931');
    await t.pump();
    expect((core.recordedInputs.last as TextInput).s, '4006381333931');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the desk goes on air with its corners', (t) async {
    final core = _core({'scan.tab': 'desk'});
    await pumpScreen(t, const ScanScreen(), core: core);
    await _some(t, 3);
    await t.tap(find.text('Use on Desk PC'));
    await _some(t, 3);
    final st = core.now.roles[core.now.me.id]![RoleId.scan]!;
    expect(st.run, RoleRun.on);
    expect(st.settings['lens'], 'back');
    expect((st.settings['desk']! as List).length, 8);
    expect(find.text('Stop the desk camera'), findsOneWidget);
    // The other pages want the camera for themselves.
    await t.tap(find.text('Page'));
    await _some(t, 3);
    expect(core.now.roles[core.now.me.id]?[RoleId.scan]?.run ?? RoleRun.off, RoleRun.off);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the page looks like its picture', (t) async {
    await shoot(t, 'Scan', const ScanScreen(), core: _core(), darkOnly: true);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('it works on small screens with large text', (t) async {
    for (final tab in ['desk', 'page', 'text', 'code']) {
      await pumpScreen(
        t,
        ScanScreen(key: ValueKey(tab)),
        core: _core({'scan.tab': tab}),
        size: const Size(320, 640),
        text: 1.6,
      );
      await _some(t, 3);
      expect(t.takeException(), isNull, reason: tab);
      await t.pumpWidget(const SizedBox());
    }
  });
}

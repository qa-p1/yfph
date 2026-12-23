import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/rules.dart';
import 'package:yfph/desk/auto/pc_auto_screen.dart';
import 'package:yfph/phone/auto/auto_screen.dart';
import 'package:yfph/ui/rule_parts.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([DeviceKind me = DeviceKind.android]) => FakeCore(
  start: FakeCore.connected(meKind: me),
  delay: Duration.zero,
);

Iterable<Tell> _told(FakeCore c, String topic) =>
    c.recordedCommands.whereType<Tell>().where((t) => t.topic == topic);

Map<String, Object?> _put(FakeCore c) =>
    _told(c, 'auto.put').last.v['rule']! as Map<String, Object?>;

void main() {
  test('rules read like sentences', () {
    final w = RuleWords(_core().now, null);
    Rule rule(Map<String, Object?> when, [List<DeckStep> then = const []]) =>
        Rule(id: 'r', when: when, then: then);
    String on(Map<String, Object?> when) => w.when(rule(when));
    expect(on({'kind': 'app', 'name': 'Zoom'}), 'When Zoom opens');
    expect(on({'kind': 'app', 'name': 'Zoom', 'open': false}), 'When Zoom closes');
    expect(on({'kind': 'walk'}), 'When I walk away');
    expect(on({'kind': 'tag', 'name': 'the desk tag'}), 'When I tap the desk tag');
    expect(
      on({
        'kind': 'time',
        'at': '09:00',
        'days': [1, 2, 3, 4, 5],
      }),
      'When it is 09:00 on weekdays',
    );
    expect(on({'kind': 'battery', 'id': 'phone-old', 'under': 20}), 'When Old phone is under 20%');
    expect(on({}), 'When I press run');
    expect(
      w.only({
        'kind': 'days',
        'days': [6, 7],
      }),
      'At the weekend',
    );
    DeckStep start(String id) => DeckStep(kind: 'yfph', args: {'do': 'start', 'id': id});
    expect(w.then(rule({}, [start('camera'), start('mic')])), 'start webcam and mic');
    expect(
      w.then(
        rule({}, const [
          DeckStep(kind: 'app', args: {'name': 'OBS'}),
        ]),
      ),
      'open OBS',
    );
    expect(
      w.then(
        rule({}, [
          start('camera'),
          start('mic'),
          const DeckStep(kind: 'yfph', args: {'do': 'quiet'}),
        ]),
      ),
      'start webcam and mic, quiet the phone',
    );
  });

  test('a rule survives its way to the computer', () {
    const r = Rule(
      id: 'a',
      when: {'kind': 'app', 'name': 'Zoom', 'open': true},
      only: [
        {'kind': 'time', 'from': '09:00', 'to': '18:00'},
      ],
      then: [DeckStep(kind: 'lock')],
      undo: true,
    );
    final back = Rule.fromJson(r.toJson('x'));
    expect(back.toJson('x'), r.toJson('x'));
    // Nothing to take back when nothing ends.
    expect(r.copyWith(when: {'kind': 'walk'}).toJson('x')['undo'], isFalse);
  });

  testWidgets('a phone makes a rule', (t) async {
    final core = _core();
    await pumpScreen(
      t,
      const AutoEditScreen(id: 'new'),
      core: core,
      size: const Size(390, 1200),
    );
    await t.pump();
    await t.tap(find.text('Choose what starts it'));
    await t.pumpAndSettle();
    await t.tap(find.text('A game starts'));
    await t.pumpAndSettle();
    expect(find.text('A game starts'), findsOneWidget);
    await t.tap(find.text('Add a condition'));
    await t.pumpAndSettle();
    await t.tap(find.text('It is one of these days'));
    await t.pumpAndSettle();
    await t.tap(find.text('At the weekend'));
    await t.pumpAndSettle();
    await t.tap(find.text('Add a step'));
    await t.pumpAndSettle();
    // Plugins are at the end of the same list.
    await t.scrollUntilVisible(
      find.text('Light on'),
      120,
      scrollable: find.byType(Scrollable).last,
    );
    await t.tap(find.text('Light on'));
    await t.pumpAndSettle();
    await t.tap(find.text('Save'));
    await t.pump();
    final r = _put(core);
    expect(r['name'], 'When a game starts');
    expect((r['when']! as Map)['kind'], 'game');
    expect(((r['only']! as List).single as Map)['days'], [6, 7]);
    final step = (r['then']! as List).single as Map;
    expect((step['args']! as Map)['plugin'], 'smart-lights');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('rules are turned off, run, and plugins added', (t) async {
    final core = _core();
    await pumpScreen(t, const AutoScreen(), core: core, size: const Size(390, 1300));
    await t.pump();
    await t.tap(find.byType(Switch).first);
    await t.pump();
    expect((_put(core)['on'], _put(core)['id']), (false, 'zoom'));
    await t.ensureVisible(find.text('What ran'));
    await t.tap(find.text('What ran'));
    await t.pumpAndSettle();
    expect(find.textContaining('Slack makes no sound'), findsOneWidget);
    await t.tapAt(const Offset(10, 10));
    await t.pumpAndSettle();
    await t.ensureVisible(find.text('Space voices'));
    await t.tap(find.text('Space voices'));
    await t.pump();
    expect(_told(core, 'plugins.get').single.v['id'], 'space-voices');
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('the computer shows a rule from left to right and changes it', (t) async {
    final core = _core(DeviceKind.windows);
    await pumpScreen(t, const PcAutoScreen(), core: core, size: const Size(1100, 1700));
    await t.pump();
    expect(find.text('Zoom opens'), findsOneWidget);
    expect(find.text('09:00 to 18:00'), findsOneWidget);
    await t.tap(find.text('Run now'));
    await t.pump();
    expect(_told(core, 'auto.run').single.v['id'], 'zoom');
    await t.tap(find.text('09:00 to 18:00'));
    await t.pump();
    await t.tap(find.byIcon(Ph.x).first);
    await t.pump();
    expect(_put(core)['only'], isEmpty);
    await t.tap(find.text('New automation'));
    await t.pump();
    expect(find.text('Choose what starts it'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('both look like their pictures and fit small screens', (t) async {
    await shoot(t, 'Auto', const AutoScreen(), core: _core(), size: const Size(390, 1048));
    await t.pumpWidget(const SizedBox());
    await shoot(
      t,
      'PCAuto',
      const YfphApp(initialLocation: '/desk/auto'),
      core: _core(DeviceKind.windows),
      size: const Size(1280, 820),
    );
    await t.pumpWidget(const SizedBox());
    for (final (page, me) in const [
      (AutoScreen(), DeviceKind.android),
      (AutoEditScreen(id: 'zoom'), DeviceKind.android),
      (PcAutoScreen(), DeviceKind.windows),
    ]) {
      await pumpScreen(t, page, core: _core(me), size: const Size(320, 700), text: 1.6);
      await t.pump();
      expect(t.takeException(), isNull);
      await t.pumpWidget(const SizedBox());
    }
  });
}

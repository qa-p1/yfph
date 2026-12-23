import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/party/party_screen.dart';
import 'package:yfph/ui/qr_card.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core([Map<String, Object?> patch = const {}]) {
  final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
  final was = core.answers['party']!;
  core.answers['party'] = (v) => {...?was(v), ...patch};
  return core;
}

RoleStatus? _role(FakeCore c) => c.now.roles[c.now.me.id]?[RoleId.party];

void main() {
  Future<FakeCore> open(WidgetTester t, [Map<String, Object?> patch = const {}]) async {
    final core = _core(patch);
    await pumpScreen(t, const PartyScreen(), core: core, size: const Size(390, 1100));
    await t.pump();
    await t.pump(const Duration(milliseconds: 50));
    return core;
  }

  testWidgets('the code is there with the page, and gone with it', (t) async {
    final core = await open(t);
    expect(_role(core)?.settings['started'], false);
    expect(find.byType(LinkCode), findsOneWidget);
    expect(find.text('3 of 8'), findsOneWidget);
    expect(find.text('Away for a moment'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
    await t.pump(const Duration(milliseconds: 50));
    expect(core.recordedCommands.whereType<StopRole>().single.role, RoleId.party);
  });

  testWidgets('a game that runs goes on without the page', (t) async {
    final core = await open(t);
    await t.tap(find.text('Buzzer'));
    await t.pump(const Duration(milliseconds: 50));
    await t.tap(find.text('Start the game'));
    await t.pump(const Duration(milliseconds: 50));
    expect(_role(core)?.settings, containsPair('started', true));
    expect(_role(core)?.settings, containsPair('mode', 'buzzer'));
    expect(find.text('Who is first?'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
    await t.pump(const Duration(milliseconds: 50));
    expect(core.recordedCommands.whereType<StopRole>(), isEmpty);
  });

  testWidgets('the first one is shown large, and the next question frees the buzzer', (t) async {
    final core = await open(t, {'winner': 3});
    await t.tap(find.text('Buzzer'));
    await t.pump(const Duration(milliseconds: 50));
    await t.tap(find.text('Start the game'));
    await t.pump(const Duration(milliseconds: 50));
    expect(find.text('Player 3 was first'), findsOneWidget);
    await t.tap(find.text('Next question'));
    await t.pump(const Duration(milliseconds: 50));
    expect(core.recordedCommands.whereType<Tell>().map((e) => e.topic), contains('party.again'));
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('somebody is only taken out after a question', (t) async {
    final core = await open(t);
    await t.tap(find.text('Player 2'));
    await t.pumpAndSettle();
    expect(find.text('Take out player 2?'), findsOneWidget);
    await t.tap(find.text('Take out'));
    await t.pumpAndSettle();
    final out = core.recordedCommands.whereType<Tell>().where((e) => e.topic == 'party.remove');
    expect(out.single.v['n'], 2);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('shot', (t) async {
    await shoot(
      t,
      'party',
      const PartyScreen(),
      core: _core({
        'players': [
          {'n': 2, 'mode': 'wheel', 'here': true},
          {'n': 3, 'mode': 'two', 'here': true},
          {'n': 4, 'mode': 'gamepad', 'here': false},
        ],
      }),
      size: const Size(390, 940),
      darkOnly: true,
    );
    await t.pumpWidget(const SizedBox());
  });
}

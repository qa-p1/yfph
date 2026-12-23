import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/sound_player.dart';
import 'package:yfph/media/sync_player.dart';
import 'package:yfph/phone/sound/sound_screen.dart';

import '../support/pump.dart';

class _Speaker implements SyncPlayer {
  final did = <String>[];

  /// What goes wrong at the next start.
  AppFailure? trouble;

  @override
  Future<void> start() async {
    if (trouble case final t?) throw t;
    did.add('start');
  }

  @override
  Future<void> stop() async => did.add('stop');
}

class _Wire implements RtcWire {
  @override
  dynamic noSuchMethod(Invocation i) => i.isGetter ? const Stream<Never>.empty() : null;
}

void main() {
  test('a phone goes from alone to together and back', () async {
    final speaker = _Speaker();
    final p = SoundPlayer(_Wire(), speaker: speaker);
    await p.start(const {'together': true});
    await p.change(const {'together': true, 'place': 'left'});
    expect(speaker.did, ['start']);
    await p.stop();
    expect(speaker.did, ['start', 'stop']);
    await p.stop();
    expect(speaker.did, ['start', 'stop']);

    speaker.trouble = const AppFailure(FailureCode.notSupported, 'No.');
    await expectLater(p.start(const {'together': true}), throwsA(isA<AppFailure>()));
    speaker.trouble = null;
    await p.start(const {'together': true});
    expect(speaker.did, ['start', 'stop', 'start']);
  });

  testWidgets('a phone that played alone joins when a second one is turned on', (t) async {
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    final me = core.now.me.id;
    await core.run(StartRole(me, RoleId.pcSound, const {'together': false}));
    await pumpScreen(t, const SoundScreen(), core: core, size: const Size(390, 1600));
    await t.tap(find.text('Speakers'));
    await t.pump(const Duration(milliseconds: 300));
    core.recordedCommands.clear();
    await t.tap(find.byType(YfSwitchRow).at(1));
    await t.pump(const Duration(milliseconds: 100));
    final start = core.recordedCommands.whereType<StartRole>().single;
    expect(start.settings['together'], true);
    expect(start.settings['place'], 'right');
    final change = core.recordedCommands.whereType<ChangeRole>().single;
    expect(change.settings, {'together': true});
    expect(find.text('Line them up'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });
}

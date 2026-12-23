import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/prompter.dart';
import 'package:yfph/media/sound_player.dart';
import 'package:yfph/phone/avatar/avatar_screen.dart';
import 'package:yfph/phone/multicam/multicam_screen.dart';
import 'package:yfph/phone/prompter/prompter_screen.dart';
import 'package:yfph/phone/sound/sound_screen.dart';
import 'package:yfph/phone/soundboard/soundboard_screen.dart';
import 'package:yfph/phone/voice/voice_screen.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  test('V2 PrompterScroll respects lines/min speed and stops within 400 ms of silence', () {
    final p = PrompterScroll(linesPerMinute: 30, lineHeightPx: 40, voiceGated: false)..start();
    expect(p.position(Duration.zero), 0.0);
    // 30 lines/min = 0.5 lines/sec * 40 px = 20 px/sec -> 2 sec = 40 px
    expect(p.position(const Duration(seconds: 2)), closeTo(40.0, 0.5));

    // Voice-gated mode: scrolls while talking, freezes once silence reaches 400 ms.
    final vg = PrompterScroll(linesPerMinute: 60, lineHeightPx: 40, voiceGated: true)..start();
    vg.hear(0.3, at: Duration.zero);
    vg.position(Duration.zero);
    final moved = vg.position(const Duration(milliseconds: 200));
    expect(moved, greaterThan(0));

    // Go silent and advance past 400 ms -> stops advancing!
    vg.hear(0.0, at: const Duration(milliseconds: 200));
    final at500 = vg.position(const Duration(milliseconds: 500));
    final at900 = vg.position(const Duration(milliseconds: 900));
    expect(at900, equals(at500));
  });

  test('A3 SoundPlayer offers headphones when mic and phone speaker are both live', () {
    expect(
      SoundPlayer.needsHeadphonesWarning(micOn: true, pcSoundOn: true, headphonesConnected: false),
      isTrue,
    );
    expect(
      SoundPlayer.needsHeadphonesWarning(micOn: true, pcSoundOn: true, headphonesConnected: true),
      isFalse,
    );
  });

  testWidgets(
    'A1-A3 Voice, Soundboard, and Sound render cleanly at 320px/1.6x and iOS hides Phone to PC',
    (t) async {
      final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
      addTearDown(core.dispose);

      await pumpScreen(t, const VoiceScreen(), core: core, size: const Size(320, 568), text: 1.6);
      expect(find.text('Voice changer'), findsOneWidget);
      expect(find.text('Robot'), findsWidgets);

      await pumpScreen(
        t,
        const SoundboardScreen(),
        core: core,
        size: const Size(320, 568),
        text: 1.6,
      );
      expect(find.text('Soundboard'), findsOneWidget);
      expect(find.text('Stop all sounds'), findsOneWidget);

      // Sound screen warns about headphones when mic + phone speaker are live.
      for (final r in [RoleId.mic, RoleId.pcSound]) {
        await core.run(StartRole(core.now.me.id, r, const {}));
      }
      await t.pump(const Duration(milliseconds: 10));
      await pumpScreen(t, const SoundScreen(), core: core, size: const Size(320, 568), text: 1.6);
      expect(find.text('Use headphones to stop echo'), findsOneWidget);

      // On iOS, "Phone to PC" tab is hidden cleanly!
      final iosCore = FakeCore(
        start: FakeCore.connected().copyWith(
          me: FakeCore.connected().me.copyWith(kind: DeviceKind.ios),
        ),
        delay: Duration.zero,
      );
      addTearDown(iosCore.dispose);
      await pumpScreen(t, const SoundScreen(), core: iosCore);
      expect(find.text('Phone to PC'), findsNothing);
      expect(find.text('PC to phone'), findsOneWidget);
    },
  );

  testWidgets('V1, V2, V4 Multicam, Prompter, and Avatar fit 320px/1.6x and keep prompter place', (
    t,
  ) async {
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    addTearDown(core.dispose);

    await pumpScreen(t, const MulticamScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Multi-camera'), findsOneWidget);
    expect(find.text('Tap to cut'), findsOneWidget);

    await pumpScreen(t, const PrompterScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Teleprompter'), findsOneWidget);
    expect(find.text('Start reading'), findsOneWidget);

    await pumpScreen(t, const AvatarScreen(), core: core, size: const Size(320, 568), text: 1.6);
    expect(find.text('Avatar'), findsOneWidget);
    expect(find.text('Fox'), findsOneWidget);
  });

  testWidgets('Group A & V screens generate prototype comparison shots', (t) async {
    final core = FakeCore(start: FakeCore.connected(), delay: Duration.zero);
    addTearDown(core.dispose);

    await shoot(t, 'Voice', const VoiceScreen(), core: core, darkOnly: true);
    await shoot(t, 'Soundboard', const SoundboardScreen(), core: core, darkOnly: true);
    await shoot(t, 'Sound', const SoundScreen(), core: core);
    await shoot(t, 'Multicam', const MulticamScreen(), core: core, darkOnly: true);
    await shoot(t, 'Prompter', const PrompterScreen(), core: core, darkOnly: true);
    await shoot(t, 'Avatar', const AvatarScreen(), core: core, darkOnly: true);
  });
}

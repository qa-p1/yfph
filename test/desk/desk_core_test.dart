import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/cameras/pc_cameras_screen.dart';
import 'package:yfph/desk/deck/pc_deck_screen.dart';
import 'package:yfph/desk/input/pc_input_screen.dart';
import 'package:yfph/desk/pair/pc_pair_screen.dart';
import 'package:yfph/desk/sound/pc_sound_screen.dart';
import 'package:yfph/desk/tray/tray_controller.dart';

import '../support/pump.dart';
import '../support/shots.dart';

void main() {
  test('S11 TrayController hides window to tray, notifies once, remembers bounds, and raises existing instance', () async {
    final dir = Directory.systemTemp.createTempSync('yfph_tray_test_');
    addTearDown(() => dir.deleteSync(recursive: true));

    var notices = 0;
    var raised = 0;
    final first = TrayController(
      dataDir: dir,
      onShowWindow: () => raised++,
      onNotifyTrayOnce: () => notices++,
    );
    addTearDown(first.dispose);

    await first.load();
    await first.saveBounds(x: 120, y: 80, width: 1200, height: 820);
    expect(await first.handleWindowClose(), isTrue);
    expect(first.windowVisible, isFalse);
    expect(notices, 1);

    // Second close stays in tray without repeating notice
    expect(await first.handleWindowClose(), isFalse);
    expect(notices, 1);

    // Single-instance claim + second instance raises the first window
    expect(await first.claimOrRaiseExisting(), isTrue);
    final second = TrayController(dataDir: dir);
    expect(await second.claimOrRaiseExisting(), isFalse);
    await Future<void>.delayed(const Duration(milliseconds: 50));
    expect(raised, 1);
    expect(first.windowVisible, isTrue);

    // Reloading restores remembered window bounds and trayNoticeShown
    final reloaded = TrayController(dataDir: dir);
    await reloaded.load();
    expect(reloaded.windowState.width, 1200);
    expect(reloaded.windowState.trayNoticeShown, isTrue);
  });

  testWidgets('S11 PCPair and TrayPopup send commands and generate shots', (t) async {
    final core = FakeCore(
      start: FakeCore.connected(meKind: DeviceKind.windows),
      delay: Duration.zero,
    );
    addTearDown(core.dispose);

    await pumpScreen(t, const PcPairScreen(), core: core, size: const Size(1024, 680));
    expect(t.takeException(), isNull);
    expect(find.text('Open yfph on your phone and scan this.'), findsOneWidget);

    await pumpScreen(t, const TrayPopup(), core: core, size: const Size(360, 620));
    expect(t.takeException(), isNull);
    await t.ensureVisible(find.text('Stop all'));
    await t.tap(find.text('Stop all'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<StopAll>().length, 1);

    final shotCore = FakeCore(
      start: FakeCore.connected(meKind: DeviceKind.windows),
      delay: Duration.zero,
    );
    addTearDown(shotCore.dispose);
    await shoot(t, 'PCPair', const PcPairScreen(), core: shotCore, size: const Size(1080, 700));
    await shoot(t, 'Tray', const TrayPopup(), core: shotCore, size: const Size(360, 640));
  });

  testWidgets(
    'S12 PCHome, PCCameras, and PCSound show setup cards, handle actions, and generate shots',
    (t) async {
      final setupState = FakeCore.connected(meKind: DeviceKind.windows).copyWith(
        setup: const [
          SetupItem(
            id: 'camera',
            state: SetupState.needed,
            title: 'Set up yfph Camera',
            why: 'Needs one-time registration',
          ),
          SetupItem(
            id: 'mic',
            state: SetupState.needed,
            title: 'Set up yfph Mic',
            why: 'Needs virtual audio cable',
          ),
        ],
      );
      final core = FakeCore(start: setupState, delay: Duration.zero);
      addTearDown(core.dispose);

      await pumpScreen(t, const PcCamerasScreen(), core: core, size: const Size(1024, 768));
      expect(find.text('Set up yfph Camera'), findsOneWidget);
      await t.tap(find.text('Set up'));
      await t.pump();
      expect(core.recordedCommands.whereType<RunSetup>().any((c) => c.id == 'camera'), isTrue);

      await pumpScreen(t, const PcSoundScreen(), core: core, size: const Size(1024, 768));
      expect(find.text('Set up yfph Mic'), findsOneWidget);

      // Generate full desktop shell screenshots matching PCHome/PCCameras/PCSound
      final deskCore = FakeCore(
        start: FakeCore.connected(meKind: DeviceKind.windows),
        delay: Duration.zero,
      );
      addTearDown(deskCore.dispose);
      for (final item in const [
        ('PCHome', '/desk/home'),
        ('PCCameras', '/desk/cameras'),
        ('PCSound', '/desk/sound'),
      ]) {
        await shoot(
          t,
          item.$1,
          ProviderScope(
            overrides: [coreProvider.overrideWithValue(deskCore)],
            child: YfphApp(initialLocation: item.$2),
          ),
          core: deskCore,
          size: const Size(1280, 800),
        );
      }
    },
  );

  testWidgets(
    'S13 PCDeck and PCInput support step adding, hotkey conflict warning, and generate shots',
    (t) async {
      final core = FakeCore(
        start: FakeCore.connected(meKind: DeviceKind.windows),
        delay: Duration.zero,
      );
      addTearDown(core.dispose);

      await pumpScreen(t, const PcDeckScreen(), core: core, size: const Size(1024, 768));
      expect(t.takeException(), isNull);
      await t.ensureVisible(find.text('Add a step'));
      await t.tap(find.text('Add a step'));
      await t.pump();
      expect(core.recordedCommands.whereType<SaveDeck>().isNotEmpty, isTrue);

      await pumpScreen(
        t,
        const PcInputScreen(takenHotkeys: {'K'}),
        core: core,
        size: const Size(1024, 768),
      );
      expect(t.takeException(), isNull);
      await t.tap(find.text('Ctrl Alt M'));
      await t.pump();
      expect(find.text('Press keys…'), findsOneWidget);
      await t.sendKeyDownEvent(LogicalKeyboardKey.keyK);
      await t.pump();
      expect(find.textContaining('already used'), findsOneWidget);

      final shotCore = FakeCore(
        start: FakeCore.connected(meKind: DeviceKind.windows),
        delay: Duration.zero,
      );
      addTearDown(shotCore.dispose);
      for (final item in const [('PCDeck', '/desk/deck'), ('PCInput', '/desk/input')]) {
        await shoot(
          t,
          item.$1,
          ProviderScope(
            overrides: [coreProvider.overrideWithValue(shotCore)],
            child: YfphApp(initialLocation: item.$2),
          ),
          core: shotCore,
          size: const Size(1280, 800),
        );
      }
    },
  );
}

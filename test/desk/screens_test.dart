import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/board/pc_board_screen.dart';
import 'package:yfph/desk/screens/pc_screens_screen.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:yfph/core/core_api.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _core({bool screens = true}) {
  final base = FakeCore.connected(meKind: DeviceKind.windows);
  final phones = base.devices.where((d) => d.kind.isPhone).toList();
  return FakeCore(
    start: base.copyWith(
      devices: [for (final d in phones) d.copyWith(link: LinkStatus.connected)],
      roles: {
        if (screens)
          for (final (i, d) in phones.take(2).indexed)
            d.id: {
              RoleId.screen: RoleStatus(
                run: RoleRun.on,
                settings: {
                  'mode': 'extend',
                  'w': i == 0 ? 1180 : 640,
                  'h': i == 0 ? 820 : 960,
                  'side': i == 0 ? 'right' : 'left',
                  'beside': '1',
                },
              ),
            },
      },
    ),
    delay: Duration.zero,
  );
}

void main() {
  testWidgets('moving a phone on the map and stopping it', (t) async {
    final core = _core();
    await pumpScreen(t, const PcScreensScreen(), core: core, size: const Size(1040, 900));
    await t.pump();
    await t.pump();
    final phone = core.now.devices.first;
    final box = find.text('2 ${phone.name}');
    await t.drag(box, const Offset(-600, 0));
    await t.pump();
    final moved = core.recordedCommands.whereType<ChangeRole>().last;
    expect(moved.phoneId, phone.id);
    expect(moved.settings, {'side': 'left', 'beside': '1'});
    await t.tap(find.text('Stop this screen').first);
    await t.pump();
    expect(core.recordedCommands.whereType<StopRole>().last.phoneId, phone.id);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('an app can stay on a phone', (t) async {
    final core = _core();
    await pumpScreen(t, const PcScreensScreen(), core: core, size: const Size(1040, 900));
    await t.pump();
    await t.pump();
    await t.tap(find.text('Keep an app here always').first);
    await t.pumpAndSettle();
    await t.tap(find.text('Discord').last);
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<ChangeRole>().last.settings, {'keep': 'Discord'});
    expect(find.text('Keep Discord here always'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a phone that is not a screen yet is opened from here', (t) async {
    final core = _core(screens: false);
    core.answers['page.open'] = (_) => const {'shown': false};
    await pumpScreen(t, const PcScreensScreen(), core: core, size: const Size(1040, 900));
    await t.pump();
    final phone = core.now.devices.first;
    await t.tap(find.text('Use it').first);
    await t.pump();
    await t.pump();
    final told = core.recordedCommands.whereType<Tell>().lastWhere((c) => c.topic == 'page.open');
    expect((told.to, told.v['page']), (phone.id, 'extended'));
    expect(find.text('Open yfph on ${phone.name} first.'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('fits a narrow window with large text', (t) async {
    await pumpScreen(
      t,
      const PcScreensScreen(),
      core: _core(),
      size: const Size(480, 700),
      text: 1.6,
    );
    await t.pump();
    await t.pump();
    expect(t.takeException(), isNull);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('a whiteboard of a phone opens in the window and closes again', (t) async {
    final core = _core();
    t.view
      ..physicalSize = const Size(1280, 820)
      ..devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(
      ProviderScope(
        overrides: [coreProvider.overrideWithValue(core)],
        child: const YfphApp(isDesktop: true, initialLocation: '/desk/screens'),
      ),
    );
    await t.pump();
    await t.pump(const Duration(seconds: 1));
    core
      ..say('board', {'do': 'open', 'ratio': 1.5})
      ..say('board', {
        'do': 'stroke',
        's': {
          'id': 1,
          'ink': 'ink',
          'w': 0.01,
          'pts': [0.1, 0.1, 0.5, 0.4, 0.3, 0.5],
        },
      });
    await t.pump();
    await t.pump(const Duration(seconds: 1));
    expect(find.byType(PcBoardScreen), findsOneWidget);
    core.say('board', {'do': 'close'});
    await t.pump();
    await t.pump(const Duration(seconds: 1));
    expect(find.byType(PcBoardScreen), findsNothing);
    await t.pumpWidget(const SizedBox());
  }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

  testWidgets('pictures', (t) async {
    await shoot(
      t,
      'PCScreens',
      const PcScreensScreen(),
      core: _core(),
      size: const Size(1040, 820),
    );
  });
}

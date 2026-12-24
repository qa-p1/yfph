import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/home/pc_home_screen.dart';
import 'package:yfph/desk/input/pc_input_screen.dart';
import 'package:yfph/desk/settings/pc_settings_screen.dart';
import 'package:yfph/ui/parts.dart';

import '../support/pump.dart';
import '../support/shots.dart';

FakeCore _pc([DeviceKind kind = DeviceKind.windows]) {
  final core = FakeCore(
    start: FakeCore.connected(meKind: kind),
    delay: Duration.zero,
  );
  addTearDown(core.dispose);
  return core;
}

Iterable<Tell> _told(FakeCore core, String topic) =>
    core.recordedCommands.whereType<Tell>().where((c) => c.topic == topic);

void main() {
  const size = Size(1100, 1400);

  testWidgets('new hotkeys are recorded, and a taken one says so', (t) async {
    final core = _pc();
    await pumpScreen(t, const PcInputScreen(), core: core, size: size);
    await t.tap(find.text('Ctrl Alt M'));
    await t.pump();
    expect(find.text('Press keys'), findsOneWidget);
    await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await t.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.keyK);
    await t.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await t.pumpAndSettle();
    expect(_told(core, 'hotkeys.set').single.v['keys'], [224, 225, 0x0E]);
    expect(find.text('Press keys'), findsNothing);

    core.answers['hotkeys.set'] = (_) => {
      'error': {'code': 'refused', 'message': 'Another app uses these keys.'},
    };
    await t.tap(find.text('Ctrl Alt V'));
    await t.pump();
    await t.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
    await t.sendKeyEvent(LogicalKeyboardKey.f4);
    await t.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
    await t.pumpAndSettle();
    expect(find.text('Alt + F4: Another app uses these keys.'), findsOneWidget);
  });

  testWidgets('another computer is paired and stands in the line', (t) async {
    final core = _pc();
    await pumpScreen(t, const PcInputScreen(), core: core, size: size);
    await t.tap(find.text('Add a device to the line'));
    await t.pumpAndSettle();
    await t.tap(find.text('MacBook'));
    await t.pumpAndSettle();
    expect(find.text('Type the code that MacBook shows.'), findsOneWidget);
    await t.enterText(
      find.descendant(of: find.byType(CodeField), matching: find.byType(EditableText)),
      '482917',
    );
    await t.pumpAndSettle();
    final pair = core.recordedCommands.whereType<PairWithCode>().single;
    expect((pair.device.id, pair.code), ('mac', '482917'));
    expect(_told(core, 'edge.set').last.v['order'], ['me', 'phone-main', 'mac']);
  });

  testWidgets('a phone is taken out of the line, and its touchpad is changed', (t) async {
    final core = _pc();
    await pumpScreen(t, const PcInputScreen(), core: core, size: size);
    await t.tap(find.text('My phone').first);
    await t.pumpAndSettle();
    await t.tap(find.text('Take it out of the line'));
    await t.pumpAndSettle();
    expect(_told(core, 'edge.set').last.v['order'], ['me']);
    await t.tap(find.text('Natural scrolling'));
    await t.pumpAndSettle();
    final feel = _told(core, 'touchpad.feel').last;
    expect((feel.to, feel.v['natural']), ('phone-main', false));
  });

  testWidgets('only Linux offers to unlock, and a Mac has no controller switch', (t) async {
    await pumpScreen(t, const PcInputScreen(), core: _pc(DeviceKind.linux), size: size);
    expect(find.text('Unlock this PC from my phone'), findsOneWidget);
    await pumpScreen(t, const PcInputScreen(), core: _pc(DeviceKind.macos), size: size);
    expect(find.text('Unlock this PC from my phone'), findsNothing);
    expect(find.text('Show as an Xbox-style controller'), findsNothing);
    expect(find.text('Control Option M'), findsOneWidget);
  });

  testWidgets('home gives a phone a job and ends a preset with a second click', (t) async {
    final core = _pc();
    await pumpScreen(t, const PcHomeScreen(), core: core, size: size);
    await t.tap(find.text('Give it a job').first);
    await t.pump(const Duration(seconds: 1));
    await t.tap(find.text('Touchpad').last);
    await t.pump(const Duration(seconds: 1));
    expect(_told(core, 'page.open').single.v['page'], 'touchpad');
    await t.tap(find.text('Gaming'));
    await t.pump(const Duration(seconds: 1));
    expect(core.recordedCommands.last, const StartPreset('gaming'));
    await t.tap(find.text('Gaming'));
    await t.pump(const Duration(seconds: 1));
    expect(core.recordedCommands.last, const StopPreset());
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('settings set up, remove, rename and forget', (t) async {
    final core = _pc();
    await pumpScreen(t, const PcSettingsScreen(), core: core, size: const Size(900, 2200));
    await t.tap(find.text('My phone'));
    await t.pumpAndSettle();
    await t.tap(find.text('Forget'));
    await t.pumpAndSettle();
    await t.tap(find.widgetWithText(YfPrimaryButton, 'Forget'));
    await t.pumpAndSettle();
    expect(core.recordedCommands.whereType<ForgetDevice>().single.id, 'phone-main');
    await t.tap(find.text('Dark'));
    await t.pumpAndSettle();
    expect(core.now.settings['theme'], 'dark');
  });

  testWidgets('the pairing page goes home by itself when a phone came', (t) async {
    final there = FakeCore.connected(meKind: DeviceKind.windows);
    final core = FakeCore(
      start: there.copyWith(devices: const []),
      delay: Duration.zero,
    );
    addTearDown(core.dispose);
    await pumpScreen(
      t,
      ProviderScope(
        overrides: [coreProvider.overrideWithValue(core)],
        child: const YfphApp(initialLocation: '/desk/pair'),
      ),
      core: core,
      size: size,
    );
    await t.pump();
    expect(find.text('Look around first'), findsOneWidget);
    core.emitState(there);
    await t.pump();
    for (var i = 0; i < 4; i++) {
      await t.pump(const Duration(milliseconds: 300));
    }
    expect(find.text('Your desk'), findsOneWidget);
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('every page works at any size', (t) async {
    for (final page in const [PcInputScreen(), PcHomeScreen(), PcSettingsScreen()]) {
      for (final (w, text) in const [(320.0, 1.0), (560.0, 1.6), (1280.0, 1.6)]) {
        await pumpScreen(t, page, core: _pc(), size: Size(w, 900), text: text);
        await t.pump(const Duration(milliseconds: 300));
        expect(t.takeException(), isNull, reason: '$page at $w');
      }
    }
    await t.pumpWidget(const SizedBox());
  });

  testWidgets('shots', (t) async {
    final core = _pc();
    for (final (name, at) in const [
      ('PCInput', '/desk/input'),
      ('PCHome', '/desk/home'),
      ('PCSettings', '/desk/settings'),
    ]) {
      await shoot(
        t,
        name,
        ProviderScope(
          overrides: [coreProvider.overrideWithValue(core)],
          child: YfphApp(initialLocation: at),
        ),
        core: core,
        size: const Size(1280, 820),
      );
    }
  });
}

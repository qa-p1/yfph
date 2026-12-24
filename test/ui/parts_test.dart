import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/deck_board.dart';
import 'package:yfph/ui/parts.dart';

import '../support/pump.dart';
import '../support/shots.dart';

Widget _allPartsPage({VoidCallback? onFix, ValueChanged<bool>? onAskResult}) {
  final fake = FakeCore.connected();
  return YfPage(
    title: 'Shared parts',
    children: [
      MuteButton(muted: false, enabled: true, onTap: () {}),
      MuteButton(muted: true, enabled: true, onTap: () {}),
      Row(
        spacing: YfSpace.cards,
        children: [
          Expanded(
            child: RoleCard(
              role: RoleId.camera,
              status: fake.roles['phone-main']![RoleId.camera],
              onTap: () {},
            ),
          ),
          Expanded(
            child: RoleCard(
              role: RoleId.touchpad,
              status: const RoleStatus(run: RoleRun.off),
              onTap: () {},
            ),
          ),
        ],
      ),
      Row(
        spacing: YfSpace.cards,
        children: [
          Expanded(
            child: PresetTile(preset: fake.presets.first, running: true, width: null, onTap: () {}),
          ),
          Expanded(
            child: PresetTile(preset: fake.presets[1], running: false, width: null, onTap: () {}),
          ),
        ],
      ),
      DeviceCard(device: fake.devices.first, roles: fake.roles['phone-main']!, onTap: () {}),
      Center(child: QrCard(offer: fake.offer!, size: 160)),
      KeyRow(
        keys: const [
          KeyItem(id: 'esc', label: 'Esc'),
          KeyItem(id: 'ctrl', label: 'Ctrl'),
          KeyItem(id: 'alt', label: 'Alt'),
          KeyItem(id: 'del', label: 'Del'),
        ],
        active: const {'ctrl'},
        locked: const {'alt'},
        onTap: (_) {},
      ),
      DeckBoard(buttons: fake.deck.pages.first.buttons.take(4).toList(), onTap: (_) {}),
      FailureCard(failure: AppFailure.of(FailureCode.needsSetup), onFix: onFix ?? () {}),
      Builder(
        builder: (context) => YfQuietButton(
          label: 'Ask confirm',
          onTap: () async {
            final ok = await ask(
              context,
              title: 'Remove device?',
              detail: 'Trust is removed on both sides.',
              yes: 'Remove',
              danger: true,
            );
            onAskResult?.call(ok);
          },
        ),
      ),
    ],
  );
}

void main() {
  testWidgets('S1 shared parts render in all states, 320px/1.6x text, and >= 44px tap targets', (
    t,
  ) async {
    var fixed = false;
    bool? askResult;
    await pumpScreen(
      t,
      _allPartsPage(onFix: () => fixed = true, onAskResult: (v) => askResult = v),
      size: const Size(320, 1400),
      text: 1.6,
    );
    expect(t.takeException(), isNull);

    for (final e in find.byType(YfPress).evaluate()) {
      expect(e.size!.height, greaterThanOrEqualTo(YfSize.minTap));
      expect(e.size!.width, greaterThanOrEqualTo(YfSize.minTap));
    }

    await t.ensureVisible(find.text('Set up'));
    await t.tap(find.text('Set up'));
    expect(fixed, isTrue);

    await t.ensureVisible(find.text('Ask confirm'));
    await t.tap(find.text('Ask confirm'));
    await t.pumpAndSettle();
    expect(find.text('Remove device?'), findsOneWidget);
    await t.tap(find.text('Remove'));
    await t.pumpAndSettle();
    expect(askResult, isTrue);
  });

  testWidgets('S1 shared parts screenshot in light and dark', (t) async {
    await shoot(t, 'ui-parts', _allPartsPage(), size: const Size(390, 1400));
  });
}

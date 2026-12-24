import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/app/router.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/slides/talk_timer.dart';

import '../support/shots.dart';

void main() {
  setUpAll(loadKitFonts);

  test('no devices opens /welcome on phone and /desk/pair on computer', () {
    expect(initialRouteFor(FakeCore.empty(meKind: DeviceKind.android)), '/welcome');
    expect(initialRouteFor(FakeCore.empty(meKind: DeviceKind.windows)), '/desk/pair');
  });

  test('a trusted device opens /home on phone and /desk/home on computer', () {
    expect(initialRouteFor(FakeCore.connected(meKind: DeviceKind.android)), '/home');
    expect(initialRouteFor(FakeCore.connected(meKind: DeviceKind.windows)), '/desk/home');
  });

  testWidgets('every route builds without error across phone and desktop sizes', (t) async {
    const sizes = [Size(320, 568), Size(390, 844), Size(1024, 768), Size(1280, 800)];

    final core = FakeCore(
      start: FakeCore.connected(meKind: DeviceKind.windows),
      delay: Duration.zero,
    );
    addTearDown(core.dispose);

    final routes = [...phoneRoutes, ...deskRoutes];
    for (final size in sizes) {
      t.view
        ..physicalSize = size
        ..devicePixelRatio = 1;
      for (final route in routes) {
        await t.pumpWidget(
          ProviderScope(
            overrides: [coreProvider.overrideWithValue(core)],
            child: YfphApp(key: ValueKey('$route-$size'), initialLocation: route),
          ),
        );
        await t.pump();
        expect(t.takeException(), isNull, reason: 'Route $route failed at $size');
      }
    }
    t.view.reset();
    // The clock of a talk goes on when its page is left.
    TalkTimer.instance.pause();
    await t.pumpWidget(const SizedBox());
  });
}

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';

import 'shots.dart';

/// Pumps [screen] wrapped in `ProviderScope`, `MaterialApp` with `yfTheme`,
/// and the requested viewport [size], [dark] palette, and [text] scale factor.
Future<void> pumpScreen(
  WidgetTester t,
  Widget screen, {
  CoreApi? core,
  Size size = const Size(390, 844),
  bool dark = false,
  double text = 1.0,
  double pixelRatio = 1.0,
  bool calm = true,
  List<Override> overrides = const [],
}) async {
  await t.runAsync(() async {
    final loaded = await loadKitFonts();
    if (loaded) {
      await Future<void>.delayed(Duration.zero);
    }
  });
  final effectiveCore = core ?? FakeCore(delay: Duration.zero);
  t.view
    ..physicalSize = size * pixelRatio
    ..devicePixelRatio = pixelRatio;
  addTearDown(t.view.reset);

  await t.pumpWidget(
    ProviderScope(
      key: UniqueKey(),
      overrides: [coreProvider.overrideWithValue(effectiveCore), ...overrides],
      child: MaterialApp(
        debugShowCheckedModeBanner: false,
        theme: yfTheme(dark ? YfBrand.yfph.dark : YfBrand.yfph.light),
        home: MediaQuery(
          data: MediaQueryData(
            size: size,
            devicePixelRatio: pixelRatio,
            textScaler: TextScaler.linear(text),
            disableAnimations: calm,
            // Screens that are the whole app follow the system.
            platformBrightness: dark ? Brightness.dark : Brightness.light,
          ),
          child: RepaintBoundary(child: screen),
        ),
      ),
    ),
  );
  await t.pump();
}

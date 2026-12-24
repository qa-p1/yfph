import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/core_api.dart';

import 'pump.dart';

bool _fontsLoaded = false;

/// Loads the `yf_kit` fonts identically to `packages/yf_kit/test/kit_test.dart`
/// so screenshots render real Bricolage Grotesque typography and Phosphor icons.
Future<bool> loadKitFonts() async {
  if (_fontsLoaded) return false;
  const files = {
    'Bricolage': 'BricolageGrotesque',
    'PhosphorRegular': 'Phosphor-Regular',
    'PhosphorBold': 'Phosphor-Bold',
    'PhosphorFill': 'Phosphor-Fill',
  };
  for (final e in files.entries) {
    final bytes = File('packages/yf_kit/fonts/${e.value}.ttf').readAsBytesSync();
    final loader = FontLoader('packages/yf_kit/${e.key}')
      ..addFont(Future.value(ByteData.sublistView(bytes)));
    await loader.load();
  }
  _fontsLoaded = true;
  return true;
}

/// Renders [screen] in light and dark mode at 2x resolution into
/// `build/shots/<name>-light.png` and `build/shots/<name>-dark.png`.
Future<void> shoot(
  WidgetTester t,
  String name,
  Widget screen, {
  CoreApi? core,
  Size size = const Size(390, 844),
  bool darkOnly = false,
  List<Override> overrides = const [],
}) async {
  await loadKitFonts();
  final modes = darkOnly ? const [true] : const [false, true];
  for (final dark in modes) {
    await pumpScreen(
      t,
      KeyedSubtree(key: UniqueKey(), child: screen),
      core: core,
      size: size,
      dark: dark,
      pixelRatio: 2.0,
      overrides: overrides,
    );
    await t.pump(const Duration(milliseconds: 300));
    final box = t.renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first);
    await t.runAsync(() async {
      final image = await box.toImage(pixelRatio: 2.0);
      final png = await image.toByteData(format: ui.ImageByteFormat.png);
      final suffix = dark ? 'dark' : 'light';
      File('build/shots/$name-$suffix.png')
        ..createSync(recursive: true)
        ..writeAsBytesSync(png!.buffer.asUint8List());
    });
  }
}

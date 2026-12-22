import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

import 'gallery.dart';

Future<void> loadKitFonts() async {
  const files = {
    'Bricolage': 'BricolageGrotesque',
    'PhosphorRegular': 'Phosphor-Regular',
    'PhosphorBold': 'Phosphor-Bold',
    'PhosphorFill': 'Phosphor-Fill',
  };
  for (final e in files.entries) {
    final bytes = File('fonts/${e.value}.ttf').readAsBytesSync();
    final loader = FontLoader('packages/yf_kit/${e.key}')
      ..addFont(Future.value(ByteData.sublistView(bytes)));
    await loader.load();
  }
}

Widget app(YfPalette p, Widget home) =>
    MaterialApp(debugShowCheckedModeBanner: false, theme: yfTheme(p), home: home);

void main() {
  setUpAll(loadKitFonts);

  for (final brand in YfBrand.all) {
    for (final p in [brand.light, brand.dark]) {
      group('${brand.name} ${p.brightness.name}', () {
        test('text is readable on everything it sits on', () {
          final pairs = <String, (Color, Color)>{
            for (final (name, bg) in [
              ('bg', p.bg),
              ('surface', p.surface),
              ('raised', p.raised),
            ]) ...{
              'ink on $name': (p.ink, bg),
              'inkSoft on $name': (p.inkSoft, bg),
              'accentText on $name': (p.accentText, bg),
              'warn on $name': (p.warn, bg),
            },
            'onAccent on accent': (p.onAccent, p.accent),
            'accentText on accentSoft': (p.accentText, p.accentSoft),
            'warn on warnSoft': (p.warn, p.warnSoft),
            'ink on tide': (p.ink, Color.alphaBlend(p.tide, p.surface)),
            'inkSoft on tide': (p.inkSoft, Color.alphaBlend(p.tide, p.surface)),
          };
          final low = {
            for (final e in pairs.entries)
              if (yfContrast(e.value.$1, e.value.$2) < 4.5)
                e.key: yfContrast(e.value.$1, e.value.$2).toStringAsFixed(2),
          };
          expect(low, isEmpty);
        });

        testWidgets('the gallery lays out on a small phone with large text', (t) async {
          t.view
            ..physicalSize = const Size(320, 3600)
            ..devicePixelRatio = 1;
          addTearDown(t.view.reset);
          await t.pumpWidget(
            app(
              p,
              MediaQuery(
                data: const MediaQueryData(
                  size: Size(320, 3600),
                  textScaler: TextScaler.linear(1.3),
                  disableAnimations: true,
                ),
                child: Gallery(name: brand.name),
              ),
            ),
          );
          expect(t.takeException(), isNull);
        });

        testWidgets('picture', (t) async {
          const size = Size(420, 1560);
          t.view
            ..physicalSize = size * 2
            ..devicePixelRatio = 2;
          addTearDown(t.view.reset);
          await t.pumpWidget(app(p, RepaintBoundary(child: Gallery(name: brand.name))));
          await t.pump(const Duration(seconds: 1));
          final box = t.renderObject<RenderRepaintBoundary>(find.byType(RepaintBoundary).first);
          await t.runAsync(() async {
            final image = await box.toImage(pixelRatio: 2);
            final png = await image.toByteData(format: ui.ImageByteFormat.png);
            File('build/gallery/${brand.name}-${p.brightness.name}.png')
              ..createSync(recursive: true)
              ..writeAsBytesSync(png!.buffer.asUint8List());
          });
        });
      });
    }
  }

  test('swatches are readable', () {
    for (final s in YfSwatch.values) {
      expect(yfContrast(s.color, s.on), greaterThan(4.5), reason: s.name);
    }
  });

  testWidgets('a switch row toggles from anywhere on the row, once', (t) async {
    final seen = <bool>[];
    await t.pumpWidget(
      app(
        YfBrand.yfph.light,
        Scaffold(
          body: YfSwitchRow(icon: Ph.moon, title: 'Dim', value: false, onChanged: seen.add),
        ),
      ),
    );
    await t.tap(find.text('Dim'));
    await t.tap(find.byType(Switch));
    expect(seen, [true, true]);
    expect(
      t.getSemantics(find.text('Dim')),
      isSemantics(label: 'Dim', hasToggledState: true, isToggled: false, hasTapAction: true),
    );
  });

  testWidgets('everything tappable is at least 44 high', (t) async {
    t.view
      ..physicalSize = const Size(420, 1800)
      ..devicePixelRatio = 1;
    addTearDown(t.view.reset);
    await t.pumpWidget(app(YfBrand.yfph.light, const Gallery(name: 'yfph')));
    for (final e in find.byType(YfPress).evaluate()) {
      expect(e.size!.height, greaterThanOrEqualTo(YfSize.minTap));
    }
  });

  testWidgets('the shell shows its sidebar only when there is room', (t) async {
    var picked = -1;
    Widget shell() => app(
      YfBrand.yfph.light,
      YfShell(
        name: 'yfph',
        items: const [YfNavItem(Ph.house, 'Home'), YfNavItem(Ph.microphone, 'Sound')],
        index: 0,
        onSelect: (i) => picked = i,
        child: const Scaffold(body: Text('page')),
      ),
    );
    addTearDown(t.view.reset);
    t.view.devicePixelRatio = 1;
    t.view.physicalSize = const Size(1280, 820);
    await t.pumpWidget(shell());
    await t.tap(find.text('Sound'));
    expect(picked, 1);
    t.view.physicalSize = const Size(400, 820);
    await t.pumpWidget(shell());
    expect(find.text('Sound'), findsNothing);
    expect(find.text('page'), findsOneWidget);
  });

  testWidgets('nothing moves when the system asks for less motion', (t) async {
    await t.pumpWidget(
      app(
        YfBrand.yfph.light,
        const MediaQuery(
          data: MediaQueryData(disableAnimations: true),
          child: Column(
            children: [
              SizedBox(height: 40, child: YfTide(fraction: 0.4)),
              YfWordmark('yfph', live: true),
            ],
          ),
        ),
      ),
    );
    await t.pump();
    expect(t.hasRunningAnimations, isFalse);
  });

  test('changing weight changes the font axis', () {
    final w = YfType.body.weight(700).fontVariations!.where((v) => v.axis == 'wght');
    expect(w.single.value, 700);
  });
}

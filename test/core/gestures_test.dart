import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/gestures.dart';
import 'package:yfph/core/models.dart';

void main() {
  test('assets/gestures.json loads bindings for Windows, macOS, and Linux', () {
    final raw = File('assets/gestures.json').readAsStringSync();
    for (final os in [DeviceKind.windows, DeviceKind.macos, DeviceKind.linux]) {
      final b = GestureBindings.fromJsonString(raw, os);
      expect(b.switchNext, isNotEmpty);
      expect(b.switchPrev, isNotEmpty);
      expect(b.allWindows, isNotEmpty);
      expect(b.showDesktop, isNotEmpty);
    }
  });

  test('tap under 180 ms and under 10 px sends left click', () {
    final events = <InputEvent>[];
    final g = Gestures(events.add, settings: const TouchpadSettings());
    g.down(1, const Offset(100, 100), Duration.zero);
    g.move(1, const Offset(104, 103), const Duration(milliseconds: 60));
    g.up(1, const Duration(milliseconds: 120));
    expect(events.whereType<ButtonInput>().toList(), [
      const ButtonInput(MouseButton.left, down: true),
      const ButtonInput(MouseButton.left, down: false),
    ]);
  });

  test('tap then down within 250 ms drags until lifted', () {
    final events = <InputEvent>[];
    final g = Gestures(events.add, settings: const TouchpadSettings());
    g.down(1, const Offset(100, 100), Duration.zero);
    g.up(1, const Duration(milliseconds: 80));
    events.clear();

    g.down(2, const Offset(100, 100), const Duration(milliseconds: 220));
    g.move(2, const Offset(130, 100), const Duration(milliseconds: 260));
    g.up(2, const Duration(milliseconds: 300));

    expect(events.first, const ButtonInput(MouseButton.left, down: true));
    expect(events.whereType<MoveInput>(), isNotEmpty);
    expect(events.last, const ButtonInput(MouseButton.left, down: false));
  });

  test('two-finger tap sends right click', () {
    final events = <InputEvent>[];
    final g = Gestures(events.add, settings: const TouchpadSettings());
    g.down(1, const Offset(100, 100), Duration.zero);
    g.down(2, const Offset(160, 100), const Duration(milliseconds: 20));
    g.up(1, const Duration(milliseconds: 90));
    g.up(2, const Duration(milliseconds: 100));
    expect(events, [
      const ButtonInput(MouseButton.right, down: true),
      const ButtonInput(MouseButton.right, down: false),
    ]);
  });

  test('two fingers landing 60 ms apart scroll and glide after release', () {
    final events = <InputEvent>[];
    final g = Gestures(events.add, settings: const TouchpadSettings());
    g.down(1, const Offset(100, 200), Duration.zero);
    g.down(2, const Offset(160, 200), const Duration(milliseconds: 60));
    g.move(1, const Offset(100, 170), const Duration(milliseconds: 90));
    g.move(2, const Offset(160, 170), const Duration(milliseconds: 90));
    final beforeUp = events.whereType<ScrollInput>().length;
    expect(beforeUp, greaterThan(0));

    g.up(1, const Duration(milliseconds: 100));
    g.up(2, const Duration(milliseconds: 100));
    // Glide emits extra decaying ScrollInput events on release.
    expect(events.whereType<ScrollInput>().length, greaterThan(beforeUp));
  });

  test('two fingers pinching > 24 px apart sends zoom', () {
    final events = <InputEvent>[];
    final g = Gestures(events.add, settings: const TouchpadSettings());
    g.down(1, const Offset(100, 150), Duration.zero);
    g.down(2, const Offset(150, 150), const Duration(milliseconds: 10));
    g.move(1, const Offset(80, 150), const Duration(milliseconds: 50));
    g.move(2, const Offset(180, 150), const Duration(milliseconds: 50));
    g.up(1, const Duration(milliseconds: 80));
    g.up(2, const Duration(milliseconds: 80));
    expect(events.whereType<ZoomInput>(), isNotEmpty);
  });

  test(
    'three fingers left/right switches apps, up shows all windows, four fingers shows desktop',
    () {
      final raw = File('assets/gestures.json').readAsStringSync();
      final bindings = GestureBindings.fromJsonString(raw, DeviceKind.windows);
      final events = <InputEvent>[];
      final g = Gestures(
        events.add,
        settings: TouchpadSettings(target: DeviceKind.windows, gestures: bindings),
      );

      // 3 fingers right -> switchNext
      g.down(1, const Offset(100, 200), Duration.zero);
      g.down(2, const Offset(130, 200), Duration.zero);
      g.down(3, const Offset(160, 200), Duration.zero);
      g.move(1, const Offset(180, 200), const Duration(milliseconds: 40));
      g.move(2, const Offset(210, 200), const Duration(milliseconds: 40));
      g.move(3, const Offset(240, 200), const Duration(milliseconds: 40));
      g.up(1, const Duration(milliseconds: 60));
      g.up(2, const Duration(milliseconds: 60));
      g.up(3, const Duration(milliseconds: 60));
      expect(events.whereType<ComboInput>().last.codes, bindings.switchNext);

      // 3 fingers up -> allWindows
      events.clear();
      g.down(1, const Offset(100, 250), Duration.zero);
      g.down(2, const Offset(130, 250), Duration.zero);
      g.down(3, const Offset(160, 250), Duration.zero);
      g.move(1, const Offset(100, 170), const Duration(milliseconds: 40));
      g.move(2, const Offset(130, 170), const Duration(milliseconds: 40));
      g.move(3, const Offset(160, 170), const Duration(milliseconds: 40));
      g.up(1, const Duration(milliseconds: 60));
      g.up(2, const Duration(milliseconds: 60));
      g.up(3, const Duration(milliseconds: 60));
      expect(events.whereType<ComboInput>().last.codes, bindings.allWindows);

      // 4 fingers -> showDesktop
      events.clear();
      g.down(1, const Offset(80, 200), Duration.zero);
      g.down(2, const Offset(110, 200), Duration.zero);
      g.down(3, const Offset(140, 200), Duration.zero);
      g.down(4, const Offset(170, 200), Duration.zero);
      g.move(1, const Offset(80, 280), const Duration(milliseconds: 40));
      g.move(2, const Offset(110, 280), const Duration(milliseconds: 40));
      g.move(3, const Offset(140, 280), const Duration(milliseconds: 40));
      g.move(4, const Offset(170, 280), const Duration(milliseconds: 40));
      g.up(1, const Duration(milliseconds: 60));
      g.up(2, const Duration(milliseconds: 60));
      g.up(3, const Duration(milliseconds: 60));
      g.up(4, const Duration(milliseconds: 60));
      expect(events.whereType<ComboInput>().last.codes, bindings.showDesktop);
    },
  );

  test('speed curve scales from 1x at slow speed up to 3x at 1200 px/s times speed setting', () {
    final g = Gestures((_) {}, settings: const TouchpadSettings(speed: 1.5));
    expect(g.speedMultiplier(0), closeTo(1.5, 0.01));
    expect(g.speedMultiplier(600), closeTo(3.0, 0.01));
    expect(g.speedMultiplier(1200), closeTo(4.5, 0.01));
    expect(g.speedMultiplier(2400), closeTo(4.5, 0.01));
  });

  test('resting thumb in bottom 15% is ignored while another finger moves the pointer', () {
    final events = <InputEvent>[];
    final g = Gestures(events.add, settings: const TouchpadSettings(padHeight: 400));
    // Thumb rests at y = 370 (bottom 15% of 400 = >= 340)
    g.down(1, const Offset(80, 370), Duration.zero);
    // Index finger moves in upper pad -> should send MoveInput, not ScrollInput
    g.down(2, const Offset(150, 150), const Duration(milliseconds: 20));
    g.move(2, const Offset(180, 150), const Duration(milliseconds: 50));
    g.up(2, const Duration(milliseconds: 80));
    g.up(1, const Duration(milliseconds: 100));

    expect(events.whereType<MoveInput>(), isNotEmpty);
    expect(events.whereType<ScrollInput>(), isEmpty);
  });

  test('cancelled touch releases held drag button', () {
    final events = <InputEvent>[];
    final g = Gestures(events.add, settings: const TouchpadSettings());
    g.down(1, const Offset(100, 100), Duration.zero);
    g.up(1, const Duration(milliseconds: 70));
    g.down(2, const Offset(100, 100), const Duration(milliseconds: 180));
    expect(events.last, const ButtonInput(MouseButton.left, down: true));
    g.cancel();
    expect(events.last, const ButtonInput(MouseButton.left, down: false));
  });
}

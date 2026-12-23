import 'package:flutter/gestures.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/gestures.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/steady_touch.dart';

void main() {
  Duration ms(int n) => Duration(milliseconds: n);
  const at = Offset(100, 100);

  test('a tremor of 12 points does not move, and still taps', () {
    final calm = SteadyTouch();
    final sent = <InputEvent>[];
    final pad = Gestures(sent.add, settings: const TouchpadSettings(padHeight: 400));
    void feed(PointerEvent e) {
      switch (calm.calm(e)) {
        case final PointerDownEvent e:
          pad.down(e.pointer, e.position, e.timeStamp);
        case final PointerMoveEvent e:
          pad.move(e.pointer, e.position, e.timeStamp);
        case final PointerUpEvent e:
          pad.up(e.pointer, e.timeStamp);
        default:
      }
    }

    feed(PointerDownEvent(pointer: 1, position: at, timeStamp: ms(0)));
    for (var i = 1; i < 12; i++) {
      final off = i.isEven ? const Offset(12, 0) : const Offset(-6, 8);
      feed(PointerMoveEvent(pointer: 1, position: at + off, timeStamp: ms(i * 10)));
    }
    feed(PointerUpEvent(pointer: 1, position: at + const Offset(9, 0), timeStamp: ms(125)));
    expect(sent.whereType<MoveInput>(), isEmpty);
    expect(sent.whereType<ButtonInput>(), hasLength(2));
  });

  test('a finger that is meant to move goes on without a jump', () {
    final calm = SteadyTouch()..calm(PointerDownEvent(pointer: 1, position: at));
    expect(calm.calm(PointerMoveEvent(pointer: 1, position: at + const Offset(20, 0))), isNull);
    final e = calm.calm(PointerMoveEvent(pointer: 1, position: at + const Offset(25, 0)));
    expect(e!.position, at + const Offset(5, 0));
  });

  test('a bounce is not a second tap, but a slow one is', () {
    final calm = SteadyTouch();
    bool down(int id, int t, [Offset p = at]) =>
        calm.calm(PointerDownEvent(pointer: id, position: p, timeStamp: ms(t))) != null;
    bool up(int id, int t) =>
        calm.calm(PointerUpEvent(pointer: id, position: at, timeStamp: ms(t))) != null;
    expect([down(1, 0), up(1, 60)], [true, true]);
    expect([down(2, 140), up(2, 180)], [false, false]);
    expect(down(3, 200, const Offset(300, 300)), isTrue);
    expect([down(4, 600), up(4, 660)], [true, true]);
  });
}

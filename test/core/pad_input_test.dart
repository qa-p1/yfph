import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/pad/input.dart';
import 'package:yfph/core/pad/state.dart';
import 'package:yfph/core/pad/tilt.dart';

void main() {
  test('two fingers on one button: it stays down until the last one leaves', () {
    final i = PadInput()
      ..press(1, {'a'})
      ..press(2, {'a', 'lt'});
    expect(i.state.buttons, PadButtons.a);
    expect(i.state.lt, 255);
    i.press(2, const {});
    expect(i.state.buttons, PadButtons.a);
    expect(i.state.lt, 0);
    i.press(1, const {});
    expect(i.state.buttons, 0);
  });

  test('sticks: up is positive, tilt adds to aiming, nothing goes over the edge', () {
    final i = PadInput()
      ..stick('left', const Offset(0, -1))
      ..stick('right', const Offset(0.8, 0))
      ..aim(const Offset(0.6, 0.5));
    expect((i.state.lx, i.state.ly), (0, 32767));
    expect(i.state.rx, 32767);
    expect(i.state.ry, closeTo(-16383, 2));
    i.stick('left', const Offset(3, 4));
    expect(i.state.lx, closeTo(0.6 * 32767, 2));
    i.letGo();
    expect(i.state.lx + i.state.rx, 0);
  });

  test('half a pedal is half a trigger, and a clutch presses its button from the middle', () {
    final i = PadInput()
      ..level('rt', 0.5)
      ..level('lb', 0.4);
    expect(i.state.rt, 128);
    expect(i.state.buttons, 0);
    i.level('lb', 0.6);
    expect(i.state.buttons, PadButtons.lb);
  });

  test('an arcade lever clicks into eight ways and presses the cross as well', () {
    final i = PadInput()..stick('eight', const Offset(0.7, -0.6));
    expect(i.state.buttons, PadButtons.dpadUp | PadButtons.dpadRight);
    i.stick('eight', const Offset(0.2, 0.1));
    expect(i.state.buttons, 0);
    i.stick('eight', const Offset(-0.9, 0.05));
    expect(i.state.buttons, PadButtons.dpadLeft);
    expect((i.state.lx, i.state.ly), (-32767, 0));
  });

  test('a finger between two arrows presses both, between two buttons only one', () {
    const cross = ['up', 'right', 'down', 'left'];
    Set<String> at(double x, double y, {bool both = true}) =>
        crossAt(Offset(x, y), both: both, clockwiseFromTop: cross);
    expect(at(0, -0.8), {'up'});
    expect(at(0.8, 0.1), {'right'});
    expect(at(-0.6, 0.6), {'left', 'down'});
    expect(at(-0.7, -0.6), {'left', 'up'});
    expect(at(0.7, -0.6, both: false), {'right'});
    expect(at(0.02, 0.02), isEmpty);
  });

  test('steering works with either side of the phone up', () {
    final t = Tilt(maxSteerDegrees: 45);
    expect(t.steer(const AccelReading(9.81, 0, 0)), 0);
    t.calibrateRest(const AccelReading(-9.81, 0, 0));
    expect(t.steer(const AccelReading(-9.81, -0.1, 0)), 0);
    // Turned right by 45 degrees the other way round.
    expect(t.steer(const AccelReading(-6.94, -6.94, 0)), closeTo(1, 0.01));
    expect(t.steer(const AccelReading(-6.94, 6.94, 0)), closeTo(-1, 0.01));
  });

  test('aiming: turning right aims right, tipping up aims up, either way round', () {
    final t = Tilt();
    // Right side up: the phone's x axis points up. Turning right is against it.
    expect(t.aim(const GyroReading(-0.5, 0, 0)).dx, 0.5);
    expect(t.aim(const GyroReading(0, -0.5, 0)).dy, -0.5);
    t.rightSideUp = false;
    expect(t.aim(const GyroReading(0.5, 0, 0)).dx, 0.5);
    expect(t.aim(const GyroReading(0, 0.5, 0)).dy, -0.5);
    expect(t.aim(const GyroReading(0.01, 0, 0)), Offset.zero);
  });
}

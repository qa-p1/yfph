import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/app/duties.dart';
import 'package:yfph/core/wake.dart';

void main() {
  test('a wake call is six times 0xFF and the address sixteen times', () {
    final mac = Wake.bytesOf('a4:bb:6d:01:02:ff')!;
    final p = Wake.packet(mac);
    expect(p, hasLength(102));
    expect(p.take(6), everyElement(0xff));
    expect(p.skip(96), mac);
    expect(Wake.bytesOf('A4-BB-6D-01-02-FF'), mac);
    expect(Wake.bytesOf('a4:bb:6d'), isNull);
    expect(Wake.bytesOf('zz:bb:6d:01:02:ff'), isNull);
  });

  group('walking away', () {
    final start = DateTime(2026);

    /// Feeds strides of [every] ms and says after how many the walk was seen.
    int? walk(StepCounter c, int strides, int every, {int from = 0}) {
      for (var i = 0; i < strides; i++) {
        final at = start.add(Duration(milliseconds: from + i * every));
        c.feed(0.2, at);
        if (c.feed(2.4, at.add(const Duration(milliseconds: 40)))) return i + 1;
      }
      return null;
    }

    test('ten steps count, once', () {
      final c = StepCounter();
      expect(walk(c, 40, 550), 10);
      expect(walk(c, 40, 550, from: 10 * 550), isNull);
      expect(walk(c, 40, 550, from: 200000), 10, reason: 'a new walk after a rest');
    });

    test('picking the phone up or shaking it does not count', () {
      expect(walk(StepCounter(), 5, 550), isNull);
      expect(walk(StepCounter(), 9, 90), isNull);
      expect(walk(StepCounter(), 40, 2000), isNull);
    });
  });
}

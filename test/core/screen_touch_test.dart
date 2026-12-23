import 'dart:convert';
import 'dart:math' as math;
import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/board.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/screen_touch.dart';

String _say(InputEvent e) => switch (e) {
  PointInput(:final x, :final y) => 'at ${x.toStringAsFixed(1)} ${y.toStringAsFixed(1)}',
  ButtonInput(:final button, :final down) => '${button.name} ${down ? 'down' : 'up'}',
  ScrollInput(:final dx, :final dy) => 'scroll ${dx.round()} ${dy.round()}',
  ZoomInput(:final d) => d > 0 ? 'in' : 'out',
  _ => '$e',
};

void main() {
  late List<String> said;
  late ScreenTouch touch;
  Duration ms(int n) => Duration(milliseconds: n);
  void down(int id, double x, double y, int t) =>
      touch.down(id, Offset(x / 100, y / 100), Offset(x, y), ms(t));
  void move(int id, double x, double y, int t) =>
      touch.move(id, Offset(x / 100, y / 100), Offset(x, y), ms(t));

  setUp(() {
    said = [];
    touch = ScreenTouch((e) => said.add(_say(e)), on: 'remote');
  });
  tearDown(() => touch.cancel());

  test('a tap clicks where the finger is', () {
    down(1, 50, 20, 0);
    touch.up(1, ms(80));
    expect(said, ['at 0.5 0.2', 'left down', 'left up']);
  });

  test('a slide drags from where the finger came down', () {
    down(1, 10, 10, 0);
    move(1, 14, 10, 10);
    move(1, 40, 10, 20);
    move(1, 60, 10, 30);
    touch.up(1, ms(40));
    expect(said, ['at 0.1 0.1', 'at 0.1 0.1', 'left down', 'at 0.4 0.1', 'at 0.6 0.1', 'left up']);
  });

  testWidgets('a hold is the right button, and lifting adds nothing', (t) async {
    down(1, 30, 30, 0);
    await t.pump(ms(500));
    touch.up(1, ms(600));
    expect(said, ['at 0.3 0.3', 'right down', 'right up']);
  });

  test('two fingers tap for the right button', () {
    down(1, 30, 30, 0);
    down(2, 60, 30, 20);
    touch
      ..up(1, ms(120))
      ..up(2, ms(130));
    expect(said.skip(1), ['right down', 'right up']);
  });

  test('two fingers scroll, and never click afterwards', () {
    down(1, 30, 30, 0);
    down(2, 60, 30, 10);
    for (var i = 1; i <= 5; i++) {
      move(1, 30, 30.0 + i * 8, i * 10);
      move(2, 60, 30.0 + i * 8, i * 10 + 1);
    }
    touch
      ..up(1, ms(100))
      ..up(2, ms(101));
    expect(said.where((s) => s.startsWith('scroll')), isNotEmpty);
    expect(said.where((s) => s.contains('down') || s == 'in' || s == 'out'), isEmpty);
  });

  test('spreading two fingers zooms, or is left to the page', () {
    down(1, 40, 50, 0);
    down(2, 60, 50, 10);
    move(1, 30, 50, 20);
    move(2, 70, 50, 30);
    move(1, 20, 50, 40);
    expect(said.last, 'in');

    var scale = 1.0;
    touch.cancel();
    said.clear();
    touch = ScreenTouch(
      (e) => said.add(_say(e)),
      on: 'remote',
      onTwo: (_, _, s) {
        scale *= s;
        return true;
      },
    );
    down(1, 40, 50, 0);
    down(2, 60, 50, 10);
    move(1, 20, 50, 20);
    move(2, 80, 50, 30);
    expect(scale, closeTo(60 / 20, 0.01));
    expect(said, ['at 0.4 0.5']);
  });

  test('a drag the system takes away lets the button go', () {
    down(1, 10, 10, 0);
    move(1, 50, 50, 10);
    touch.cancel();
    expect(said.last, 'left up');
  });

  test('the pressure curve starts and ends where the pen does', () {
    for (final c in [-1.0, 0.0, 0.35, 1.0]) {
      final f = PenFeel(curve: c);
      expect(f.strength(0), 0);
      expect(f.strength(1), 1);
    }
    expect(const PenFeel(curve: 0.5).strength(0.5), lessThan(0.5));
    expect(const PenFeel(curve: -0.5).strength(0.5), greaterThan(0.5));
    expect(const PenFeel(pressure: false).strength(0.1), 1);
  });

  test('a pen that leans right has a tilt to the right', () {
    // It points to the left then, which is minus a quarter turn.
    final (x, y) = penTilt(math.pi / 6, -math.pi / 2);
    expect(x, closeTo(30, 0.1));
    expect(y, closeTo(0, 0.1));
    // Leaning towards the person: it points up and away.
    expect(penTilt(math.pi / 6, 0).$2, closeTo(30, 0.1));
  });

  test('point and pen messages go through JSON', () {
    for (final m in [
      const PointInput(0.25, 0.5, on: 'remote').toWire(),
      const PenInput(0.1, 0.2, on: 'draw', pressure: 0.7, tiltX: 12, down: true).toWire(),
    ]) {
      final back = jsonDecode(jsonEncode(m.toJson())) as Map<String, Object?>;
      expect(WireMessage.fromJson(back), m);
    }
  });

  group('board', () {
    void line(Board b, double y) => b
      ..begin('ink', 0.004, Offset(0.1, y), 0.5)
      ..more(Offset(0.5, y), 0.5)
      ..more(Offset(0.9, y), 0.5)
      ..end();

    test('another device sees the same after drawing, rubbing out, undo and redo', () {
      final there = Board();
      final here = Board(
        onChange: (c) => there.apply((jsonDecode(jsonEncode(c)) as Map).cast<String, Object?>()),
      );
      void same() => expect(
        [for (final s in there.strokes) (s.id, s.length)],
        [for (final s in here.strokes) (s.id, s.length)],
      );
      line(here, 0.1);
      line(here, 0.2);
      line(here, 0.3);
      same();
      here.erase(const Offset(0.7, 0.2), 0.01);
      expect(here.strokes.length, 2);
      same();
      here.undo();
      expect([for (final s in here.strokes) s.id], [1, 2, 3]);
      same();
      here
        ..undo()
        ..undo()
        ..redo();
      expect(here.strokes.length, 2);
      same();
      here.clear();
      same();
      here.undo();
      expect(here.strokes.length, 2);
      same();
    });

    test('the PDF points at its own objects', () {
      final b = Board();
      line(b, 0.2);
      final pdf = latin1.decode(
        b.pdf((_) => const Color(0xFF000000), paper: const Color(0xFFFFFFFF)),
      );
      final start = int.parse(RegExp(r'startxref\n(\d+)').firstMatch(pdf)!.group(1)!);
      expect(pdf.substring(start), startsWith('xref'));
      final rows = RegExp(r'^(\d{10}) 00000 n', multiLine: true).allMatches(pdf).toList();
      expect(rows.length, 5);
      for (final (i, r) in rows.indexed) {
        expect(pdf.substring(int.parse(r.group(1)!)), startsWith('${i + 1} 0 obj'));
      }
    });
  });
}

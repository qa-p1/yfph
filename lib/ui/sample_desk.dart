import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Where the corners of the drawn page are, from 0 to 1.
const sampleCorners = [0.16, 0.2017, 0.7575, 0.1667, 0.8325, 0.7317, 0.235, 0.7667];

/// A drawn page on a wooden desk, for pages shown with made-up devices.
class SampleDesk extends StatelessWidget {
  const SampleDesk({super.key});

  @override
  Widget build(BuildContext context) => CustomPaint(painter: _DeskPainter(YfBrand.yfph.light));
}

class _DeskPainter extends CustomPainter {
  const _DeskPainter(this.p);

  final YfPalette p;

  /// The picture is 400 by 600.
  static const _w = 400.0, _h = 600.0;

  @override
  void paint(Canvas canvas, Size size) {
    final k = size.width / _w > size.height / _h ? size.width / _w : size.height / _h;
    canvas
      ..clipRect(Offset.zero & size)
      ..translate((size.width - _w * k) / 2, (size.height - _h * k) / 2)
      ..scale(k);
    final wood = Color.lerp(YfSwatch.apricot.color, YfSwatch.night.color, .5)!;
    final line = Paint()
      ..color = Color.lerp(wood, YfSwatch.night.color, .2)!
      ..strokeWidth = 2;
    canvas.drawRect(const Rect.fromLTWH(0, 0, _w, _h), Paint()..color = wood);
    for (final y in const [90.0, 210.0, 330.0, 450.0, 560.0]) {
      canvas.drawLine(Offset(0, y), Offset(_w, y), line);
    }
    void bar(double x, double y, double w, double h, Color c) => canvas.drawRRect(
      RRect.fromRectAndRadius(Rect.fromLTWH(x, y, w, h), const Radius.circular(3)),
      Paint()..color = c,
    );
    canvas
      ..translate(200, 300)
      ..rotate(-5 * 3.14159265 / 180)
      ..translate(-200, -300);
    bar(80, 110, 240, 340, p.surface);
    bar(108, 144, 110, 14, p.ink);
    for (final (y, w) in const [
      (180.0, 180.0),
      (196.0, 168.0),
      (212.0, 184.0),
      (228.0, 120.0),
      (262.0, 184.0),
      (278.0, 150.0),
      (294.0, 176.0),
    ]) {
      bar(108, y, w, 6, Color.lerp(p.surface, p.ink, .4)!);
    }
    bar(108, 326, 184, 80, p.accentSoft);
    canvas.drawPath(
      Path()..addPolygon(const [
        Offset(118, 392),
        Offset(150, 362),
        Offset(180, 376),
        Offset(214, 344),
        Offset(250, 356),
        Offset(282, 334),
      ], false),
      Paint()
        ..color = p.accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 4
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
  }

  @override
  bool shouldRepaint(_DeskPainter old) => false;
}

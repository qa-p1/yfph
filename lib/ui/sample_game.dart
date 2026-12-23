import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// A drawn racing game, for pages shown with made-up devices.
class SampleGame extends StatelessWidget {
  const SampleGame({super.key});

  @override
  Widget build(BuildContext context) =>
      const CustomPaint(painter: _GamePainter(), child: SizedBox.expand());
}

class _GamePainter extends CustomPainter {
  const _GamePainter();

  @override
  void paint(Canvas canvas, Size size) {
    final day = YfBrand.yfph.light;
    final night = YfBrand.yfph.dark;
    final w = size.width;
    final h = size.height;
    final ground = h * 0.52;
    final paint = Paint()..isAntiAlias = true;
    void shape(List<Offset> pts, Color c) =>
        canvas.drawPath(Path()..addPolygon(pts, true), paint..color = c);
    canvas
      ..clipRect(Offset.zero & size)
      ..drawRect(Offset.zero & size, paint..color = YfSwatch.apricot.color)
      ..drawCircle(Offset(w * 0.72, h * 0.33), h * 0.13, paint..color = YfSwatch.sun.color);
    for (final (a, top, b) in [(-0.05, 0.3, 0.28), (0.22, 0.24, 0.62), (0.6, 0.34, 1.08)]) {
      shape([
        Offset(w * a, ground),
        Offset(w * (a + b) / 2, h * top),
        Offset(w * b, ground),
      ], YfSwatch.plum.color);
    }
    canvas.drawRect(Rect.fromLTRB(0, ground, w, h), paint..color = YfSwatch.pine.color);
    shape([
      Offset(w * 0.46, ground),
      Offset(w * 0.54, ground),
      Offset(w * 0.94, h),
      Offset(w * 0.06, h),
    ], night.raised);
    for (final (y, n) in [(0.52, 0.006), (0.7, 0.014), (0.92, 0.03)]) {
      shape([
        Offset(w * (0.5 - n / 2), h * y),
        Offset(w * (0.5 + n / 2), h * y),
        Offset(w * (0.5 + n), h * (y + n * 5)),
        Offset(w * (0.5 - n), h * (y + n * 5)),
      ], day.surface);
    }
    final car = YfSwatch.brick.color;
    shape([
      Offset(w * 0.42, h * 0.76),
      Offset(w * 0.58, h * 0.76),
      Offset(w * 0.61, h * 0.9),
      Offset(w * 0.39, h * 0.9),
    ], car);
    canvas
      ..drawRRect(
        RRect.fromLTRBR(w * 0.38, h * 0.88, w * 0.62, h * 0.98, const Radius.circular(10)),
        paint..color = Color.lerp(car, night.bg, 0.3)!,
      )
      ..drawRRect(
        RRect.fromLTRBR(w * 0.43, h * 0.78, w * 0.57, h * 0.85, const Radius.circular(6)),
        paint..color = night.accentSoft,
      );
  }

  @override
  bool shouldRepaint(_GamePainter old) => false;
}

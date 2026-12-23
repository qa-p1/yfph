import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// A drawn computer desktop with two windows, for pages shown with made-up devices.
class SampleDesktop extends StatelessWidget {
  const SampleDesktop({super.key, this.windows = true});

  final bool windows;

  @override
  Widget build(BuildContext context) => Semantics(
    image: true,
    label: 'Computer desktop',
    child: ClipRect(
      child: CustomPaint(painter: _DesktopPainter(windows), child: const SizedBox.expand()),
    ),
  );
}

class _DesktopPainter extends CustomPainter {
  const _DesktopPainter(this.windows);

  final bool windows;

  @override
  void paint(Canvas canvas, Size size) {
    final day = YfBrand.yfph.light;
    final night = YfBrand.yfph.dark;
    // Drawn on 1280 by 800 and cut to the box, as a wallpaper is.
    final scale = size.width / 1280 > size.height / 800 ? size.width / 1280 : size.height / 800;
    canvas
      ..translate((size.width - 1280 * scale) / 2, (size.height - 800 * scale) / 2)
      ..scale(scale);
    final paint = Paint()..isAntiAlias = true;
    void box(double x, double y, double w, double h, double r, Color c) => canvas.drawRRect(
      RRect.fromRectAndRadius(Rect.fromLTWH(x, y, w, h), Radius.circular(r)),
      paint..color = c,
    );
    void hill(double a, double b, double c, double d, Color color) => canvas.drawPath(
      Path()
        ..moveTo(0, a)
        ..quadraticBezierTo(320, b, 640, c)
        ..quadraticBezierTo(960, 2 * c - b, 1280, d)
        ..lineTo(1280, 800)
        ..lineTo(0, 800)
        ..close(),
      paint..color = color,
    );
    box(0, 0, 1280, 800, 0, night.accentSoft);
    hill(560, 380, 520, 440, day.accent.withValues(alpha: 0.72));
    hill(660, 520, 640, 600, night.accent.withValues(alpha: 0.6));
    if (windows) {
      box(120, 90, 700, 470, 14, day.raised);
      box(120, 90, 700, 44, 14, day.bg);
      for (final (i, c) in [
        YfSwatch.brick.color,
        YfSwatch.sun.color,
        YfSwatch.pine.color,
      ].indexed) {
        canvas.drawCircle(Offset(146.0 + i * 22, 112), 6, paint..color = c);
      }
      box(150, 160, 150, 370, 8, day.bg);
      for (var i = 0; i < 8; i++) {
        box(166, 180 + i * 38, const [110.0, 92.0, 74.0][i % 3], 12, 4, day.inkFaint);
      }
      box(330, 160, 460, 190, 10, day.accentSoft);
      canvas.drawPath(
        Path()
          ..moveTo(350, 320)
          ..lineTo(430, 250)
          ..lineTo(500, 290)
          ..lineTo(590, 200)
          ..lineTo(680, 240)
          ..lineTo(770, 180),
        Paint()
          ..color = day.accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = 7
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round,
      );
      for (var i = 0; i < 6; i++) {
        box(330, 374 + i * 28, const [440.0, 380.0, 320.0, 260.0][i % 4], 11, 4, day.line);
      }
      box(880, 190, 300, 380, 14, night.surface);
      for (var i = 0; i < 7; i++) {
        final w = const [200.0, 160.0, 230.0, 130.0][i % 4];
        box(906, 226 + i * 46, w, 14, 5, i % 3 == 0 ? night.accent : night.off);
      }
    }
    box(440, 738, 400, 48, 16, night.bg.withValues(alpha: 0.7));
    for (final (i, c) in [
      night.accent,
      day.surface,
      YfSwatch.sun.color,
      YfSwatch.brick.color,
      YfSwatch.pine.color,
      day.inkFaint,
    ].indexed) {
      box(462.0 + i * 62, 748, 28, 28, 8, c);
    }
  }

  @override
  bool shouldRepaint(_DesktopPainter old) => old.windows != windows;
}

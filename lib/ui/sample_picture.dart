import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// A drawn person at a desk, for pages shown with made-up devices.
class SamplePicture extends StatelessWidget {
  const SamplePicture({super.key, this.framed = false});

  /// With the corners that show a face being followed.
  final bool framed;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Container(
      color: p.raised,
      child: CustomPaint(
        painter: _PortraitPreviewPainter(p: p, showFrame: framed),
      ),
    );
  }
}

class _PortraitPreviewPainter extends CustomPainter {
  const _PortraitPreviewPainter({required this.p, required this.showFrame});

  final YfPalette p;
  final bool showFrame;

  @override
  void paint(Canvas canvas, Size size) {
    // Wall & desk split
    canvas.drawRect(Offset.zero & size, Paint()..color = p.raised);
    canvas.drawRect(
      Rect.fromLTWH(0, size.height * 0.72, size.width, size.height * 0.28),
      Paint()..color = p.surface,
    );

    // Framed picture on wall
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(size.width * 0.08, size.height * 0.1, size.width * 0.3, size.height * 0.26),
        const Radius.circular(10),
      ),
      Paint()..color = p.accentSoft,
    );

    // Person torso & head
    final cx = size.width * 0.5;
    final cy = size.height * 0.45;
    final shoulder = Path()
      ..moveTo(cx - size.width * 0.34, size.height)
      ..quadraticBezierTo(cx - size.width * 0.32, size.height * 0.68, cx, size.height * 0.66)
      ..quadraticBezierTo(
        cx + size.width * 0.32,
        size.height * 0.68,
        cx + size.width * 0.34,
        size.height,
      )
      ..close();
    canvas.drawPath(shoulder, Paint()..color = p.ink);
    canvas.drawOval(
      Rect.fromCenter(center: Offset(cx, cy), width: size.width * 0.36, height: size.height * 0.34),
      Paint()..color = YfSwatch.apricot.color,
    );

    // Face framing brackets
    if (showFrame) {
      final box = Rect.fromCenter(
        center: Offset(cx, cy),
        width: size.width * 0.4,
        height: size.height * 0.36,
      );
      final paint = Paint()
        ..color = p.accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 4
        ..strokeCap = StrokeCap.round;
      const l = 20.0;
      canvas.drawPath(
        Path()
          ..moveTo(box.left, box.top + l)
          ..lineTo(box.left, box.top)
          ..lineTo(box.left + l, box.top)
          ..moveTo(box.right - l, box.top)
          ..lineTo(box.right, box.top)
          ..lineTo(box.right, box.top + l)
          ..moveTo(box.left, box.bottom - l)
          ..lineTo(box.left, box.bottom)
          ..lineTo(box.left + l, box.bottom)
          ..moveTo(box.right - l, box.bottom)
          ..lineTo(box.right, box.bottom)
          ..lineTo(box.right, box.bottom - l),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(_PortraitPreviewPainter old) => old.p != p || old.showFrame != showFrame;
}

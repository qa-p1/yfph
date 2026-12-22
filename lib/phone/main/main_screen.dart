import 'dart:math' as math;

import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Welcome screen (`Main.png`) shown until the first device is paired.
class MainScreen extends StatelessWidget {
  const MainScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPage(
      bottom: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          YfPrimaryButton(
            label: 'Connect a computer',
            icon: Ph.plug,
            onTap: () => context.push('/pair'),
          ),
          YfQuietButton(
            label: 'Look around first',
            icon: Ph.eye,
            onPage: true,
            onTap: () => context.go('/home'),
          ),
        ],
      ),
      children: [
        const Align(alignment: AlignmentDirectional.centerStart, child: YfWordmark('yfph')),
        Semantics(
          image: true,
          label: "A phone acting as a computer's webcam",
          child: SizedBox(
            height: 248,
            child: CustomPaint(
              painter: _HeroIllustrationPainter(p),
              size: const Size(double.infinity, 248),
            ),
          ),
        ),
        Text(
          'Your phone is the hardware your PC is missing.',
          style: YfType.display.copyWith(color: p.ink),
        ),
        Text(
          'Webcam, mic, touchpad, controller, second screen and more. Free, private, no account.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
      ],
    );
  }
}

class _HeroIllustrationPainter extends CustomPainter {
  const _HeroIllustrationPainter(this.p);

  final YfPalette p;

  @override
  void paint(Canvas canvas, Size size) {
    final scale = math.min(size.width / 350, size.height / 270);
    canvas.save();
    canvas.translate((size.width - 350 * scale) / 2, (size.height - 270 * scale) / 2);
    canvas.scale(scale);

    // Desk base
    canvas.drawRRect(
      RRect.fromRectAndCorners(
        const Rect.fromLTWH(20, 224, 246, 26),
        topLeft: const Radius.circular(14),
        topRight: const Radius.circular(14),
      ),
      Paint()..color = p.accentSoft,
    );

    // Monitor stand
    canvas.drawRect(const Rect.fromLTWH(118, 210, 50, 16), Paint()..color = p.line);

    // Monitor shell
    canvas.drawRRect(
      RRect.fromRectAndRadius(const Rect.fromLTWH(44, 58, 198, 152), const Radius.circular(14)),
      Paint()..color = p.ink,
    );
    // Monitor screen
    canvas.drawRRect(
      RRect.fromRectAndRadius(const Rect.fromLTWH(54, 68, 178, 132), const Radius.circular(8)),
      Paint()..color = p.accent,
    );
    // Person silhouette on screen
    canvas.drawCircle(const Offset(143, 128), 24, Paint()..color = YfSwatch.apricot.color);
    final torso = Path()
      ..moveTo(100, 200)
      ..quadraticBezierTo(102, 160, 143, 158)
      ..quadraticBezierTo(184, 160, 186, 200)
      ..close();
    canvas.drawPath(torso, Paint()..color = p.bg);
    final hair = Path()
      ..moveTo(117, 128)
      ..quadraticBezierTo(114, 96, 143, 96)
      ..quadraticBezierTo(172, 96, 169, 128)
      ..quadraticBezierTo(160, 110, 143, 112)
      ..quadraticBezierTo(126, 110, 117, 128)
      ..close();
    canvas.drawPath(hair, Paint()..color = YfSwatch.night.color);

    // Phone shell
    canvas.drawRRect(
      RRect.fromRectAndRadius(const Rect.fromLTWH(246, 84, 78, 156), const Radius.circular(18)),
      Paint()..color = p.ink,
    );
    canvas.drawRRect(
      RRect.fromRectAndRadius(const Rect.fromLTWH(253, 91, 64, 142), const Radius.circular(12)),
      Paint()..color = YfSwatch.mist.color,
    );
    // Phone camera lens
    canvas.drawCircle(const Offset(285, 134), 20, Paint()..color = p.ink);
    canvas.drawCircle(const Offset(285, 134), 12, Paint()..color = p.accent);
    canvas.drawCircle(const Offset(290, 129), 4, Paint()..color = p.onAccent);
    // Record indicator dot
    canvas.drawCircle(const Offset(285, 199), 15, Paint()..color = p.bg);
    canvas.drawCircle(const Offset(285, 199), 7, Paint()..color = p.warn);

    // Dotted link arc
    final dotPaint = Paint()..color = p.accent;
    for (var i = 0; i < 6; i++) {
      final t = i / 5.0;
      final x = 196 + (276 - 196) * t;
      final y = 42 - 22 * math.sin(t * math.pi);
      canvas.drawCircle(Offset(x, y), 3.2, dotPaint);
    }

    canvas.restore();
  }

  @override
  bool shouldRepaint(_HeroIllustrationPainter old) => old.p != p;
}

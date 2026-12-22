import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';

import 'palette.dart';
import 'tokens.dart';

/// The family's progress: a tinted tide that rises across a surface, its
/// leading edge a slow wave. Put it behind the content of a card.
class YfTide extends StatefulWidget {
  const YfTide({super.key, required this.fraction, this.color, this.active = true, this.child});

  /// 0 to 1, or null while the size is unknown (a drifting band instead).
  final double? fraction;

  /// Defaults to the palette's tide colour.
  final Color? color;

  /// Whether the edge moves. False while paused.
  final bool active;
  final Widget? child;

  @override
  State<YfTide> createState() => _YfTideState();
}

class _YfTideState extends State<YfTide> with SingleTickerProviderStateMixin {
  late final _wave = AnimationController(vsync: this, duration: YfMotion.wave);

  void _sync() {
    final moving = widget.active && !context.yfCalm && (widget.fraction ?? 0) < 1;
    if (moving && !_wave.isAnimating) _wave.repeat();
    if (!moving) _wave.stop();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(YfTide old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _wave.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final color = widget.color ?? context.yf.tide;
    return TweenAnimationBuilder<double>(
      tween: Tween(end: widget.fraction ?? -1),
      duration: context.yfCalm ? Duration.zero : YfMotion.tide,
      curve: Curves.easeOutCubic,
      builder: (context, f, child) => CustomPaint(
        painter: _TidePainter(
          fraction: widget.fraction == null ? null : f.clamp(0, 1),
          color: color,
          wave: _wave,
        ),
        child: child,
      ),
      child: widget.child,
    );
  }
}

class _TidePainter extends CustomPainter {
  _TidePainter({required this.fraction, required this.color, required this.wave})
    : super(repaint: wave);

  final double? fraction;
  final Color color;
  final Animation<double> wave;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()..color = color;
    final t = wave.value;
    final f = fraction;
    if (f == null) {
      final w = size.width * 0.35;
      final rect = Rect.fromLTWH(t * (size.width + w) - w, 0, w, size.height);
      paint.shader = LinearGradient(
        colors: [color.withValues(alpha: 0), color, color.withValues(alpha: 0)],
      ).createShader(rect);
      canvas.drawRect(rect, paint);
      return;
    }
    if (f <= 0) return;
    if (f >= 1) {
      canvas.drawRect(Offset.zero & size, paint);
      return;
    }
    final edge = size.width * f;
    final path = Path()
      ..moveTo(0, 0)
      ..lineTo(edge, 0);
    const steps = 24;
    for (var i = 0; i <= steps; i++) {
      final y = i / steps;
      path.lineTo(edge + 3 * math.sin((y + t) * 2 * math.pi), y * size.height);
    }
    path
      ..lineTo(0, size.height)
      ..close();
    canvas.drawPath(path, paint);
  }

  @override
  bool shouldRepaint(_TidePainter old) => old.fraction != fraction || old.color != color;
}

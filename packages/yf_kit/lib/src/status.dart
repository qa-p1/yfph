import 'package:material_ui/material_ui.dart';

import 'palette.dart';
import 'tokens.dart';
import 'type.dart';

/// A small fact: `USB`, `92%`, `Android only`. Never a button.
class YfPill extends StatelessWidget {
  const YfPill(this.label, {super.key, this.icon, this.accent = false, this.onPicture = false});

  final String label;
  final IconData? icon;

  /// Tinted with the app's colour: this is the one in use.
  final bool accent;

  /// Dark and opaque, for sitting on top of a picture or video.
  final bool onPicture;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final (bg, fg) = onPicture
        ? (const Color(0xFF0A1030), const Color(0xFFFFFFFF))
        : accent
        ? (p.accentSoft, p.accentText)
        : (p.raised, p.inkSoft);
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 4),
      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(YfRadii.pill)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        spacing: 5,
        children: [
          if (icon != null) Icon(icon, size: 14, color: fg),
          Text(label, maxLines: 1, style: YfType.small.copyWith(color: fg)),
        ],
      ),
    );
  }
}

/// Something is using the camera, mic or screen right now. Always shown while
/// that is true.
class YfLive extends StatelessWidget {
  const YfLive(this.label, {super.key});

  final String label;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      liveRegion: true,
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 11, vertical: 6),
        decoration: BoxDecoration(color: p.warnSoft, borderRadius: BorderRadius.circular(12)),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          spacing: 6,
          children: [
            Container(
              width: 8,
              height: 8,
              decoration: BoxDecoration(color: p.warn, shape: BoxShape.circle),
            ),
            Text(label, maxLines: 1, style: YfType.small.copyWith(fontSize: 13, color: p.warn)),
          ],
        ),
      ),
    );
  }
}

/// A sound level as bars. Feed it the newest [levels], each 0 to 1.
class YfMeter extends StatelessWidget {
  const YfMeter({super.key, required this.levels, this.height = 44, this.color});

  final List<double> levels;
  final double height;
  final Color? color;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: CustomPaint(
      size: Size(double.infinity, height),
      painter: _MeterPainter(List.of(levels), color ?? context.yf.accent),
    ),
  );
}

class _MeterPainter extends CustomPainter {
  _MeterPainter(this.levels, this.color);
  final List<double> levels;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    if (levels.isEmpty) return;
    const gap = 3.0;
    final step = size.width / levels.length;
    final w = (step - gap).clamp(1.0, 6.0);
    final paint = Paint()..color = color;
    for (var i = 0; i < levels.length; i++) {
      final h = (levels[i].clamp(0.0, 1.0) * size.height).clamp(w, size.height);
      canvas.drawRRect(
        RRect.fromRectAndRadius(
          Rect.fromCenter(center: Offset((i + 0.5) * step, size.height / 2), width: w, height: h),
          Radius.circular(w / 2),
        ),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(_MeterPainter old) => old.color != color || !_same(old.levels, levels);

  static bool _same(List<double> a, List<double> b) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }
}

import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/board.dart';
import 'package:yfph/core/screen_touch.dart';
import 'package:yfph/ui/board_view.dart';
import 'package:yfph/ui/kept.dart';

/// A key beside the pen pad. Give it [onHold] to work only while it is held.
class SideKey extends StatelessWidget {
  const SideKey({
    super.key,
    required this.icon,
    required this.label,
    required this.size,
    this.onTap,
    this.onLongPress,
    this.onHold,
    this.on = false,
    this.hint,
  });

  final IconData icon;
  final String label;
  final double size;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final ValueChanged<bool>? onHold;
  final bool on;
  final String? hint;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final dead = onTap == null && onHold == null;
    final small = size < 90;
    final body = SizedBox(
      width: size,
      height: small ? 58 : 92,
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        spacing: small ? YfSpace.xs : YfSpace.s,
        children: [
          Icon(
            icon,
            size: small ? 20 : 26,
            color: on
                ? p.onAccent
                : dead
                ? p.inkFaint
                : p.accent,
          ),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: YfSpace.xs),
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Text(
                label,
                maxLines: 1,
                style: YfType.caption.copyWith(
                  color: on
                      ? p.onAccent
                      : dead
                      ? p.inkSoft
                      : p.ink,
                ),
              ),
            ),
          ),
        ],
      ),
    );
    final hold = onHold;
    final key = YfPress(
      onTap: hold != null ? () {} : onTap,
      onLongPress: onLongPress,
      radius: YfRadii.primary,
      color: on ? p.accent : p.surface,
      selected: on ? true : null,
      label: hint == null ? label : '$label. $hint',
      haptic: true,
      child: body,
    );
    if (hold == null) return key;
    return Listener(
      onPointerDown: (_) => hold(true),
      onPointerUp: (_) => hold(false),
      onPointerCancel: (_) => hold(false),
      child: key,
    );
  }
}

/// How the force of the hand becomes the strength of the line.
class PressureCard extends StatelessWidget {
  const PressureCard({super.key, required this.curve, required this.onChanged});

  final double curve;
  final ValueChanged<double> onChanged;

  String get _says => switch (curve) {
    < -0.5 => 'Strong at a light touch',
    < -0.12 => 'Quick start, soft finish',
    < 0.12 => 'Even, just as you press',
    < 0.6 => 'Soft start, firm finish',
    _ => 'For a firm hand',
  };

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Pressure', style: YfType.strong.copyWith(color: p.ink)),
          SizedBox(
            height: 96,
            child: CustomPaint(painter: _CurvePainter(PenFeel(curve: curve), p.accent, p.line)),
          ),
          Text(_says, style: YfType.caption.copyWith(color: p.inkSoft)),
          Semantics(
            label: 'Pressure curve',
            value: _says,
            child: Slider(value: curve, min: -1, onChanged: onChanged),
          ),
        ],
      ),
    );
  }
}

class _CurvePainter extends CustomPainter {
  const _CurvePainter(this.feel, this.ink, this.line);

  final PenFeel feel;
  final Color ink;
  final Color line;

  @override
  void paint(Canvas canvas, Size size) {
    final r = const Offset(4, 4) & Size(size.width - 8, size.height - 8);
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round
      ..strokeWidth = 3
      ..color = line;
    canvas
      ..drawLine(r.topLeft, r.bottomLeft, paint)
      ..drawLine(r.bottomLeft, r.bottomRight, paint);
    final path = Path()..moveTo(r.left, r.bottom);
    for (var i = 1; i <= 40; i++) {
      final x = i / 40;
      path.lineTo(r.left + x * r.width, r.bottom - feel.strength(x) * r.height);
    }
    canvas.drawPath(
      path,
      paint
        ..color = ink
        ..strokeWidth = 5
        ..strokeJoin = StrokeJoin.round,
    );
  }

  @override
  bool shouldRepaint(_CurvePainter old) => old.feel.curve != feel.curve || old.ink != ink;
}

/// Colour and thickness of the pen on the whiteboard.
class PenCard extends StatelessWidget {
  const PenCard({
    super.key,
    required this.ink,
    required this.width,
    required this.onInk,
    required this.onWidth,
  });

  final String ink;
  final double width;
  final ValueChanged<String> onInk;
  final ValueChanged<double> onWidth;

  static const _names = {
    'ink': 'Black',
    'cobalt': 'Blue',
    'brick': 'Red',
    'pine': 'Green',
    'sun': 'Yellow',
  };

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Pen', style: YfType.strong.copyWith(color: p.ink)),
          Wrap(
            alignment: WrapAlignment.spaceBetween,
            children: [
              for (final i in boardInks)
                YfPress(
                  radius: YfSize.minTap / 2,
                  selected: i == ink,
                  label: _names[i],
                  onTap: () => onInk(i),
                  child: SizedBox.square(
                    dimension: YfSize.minTap - 4,
                    child: Center(
                      child: Container(
                        width: i == ink ? 32 : 24,
                        height: i == ink ? 32 : 24,
                        decoration: BoxDecoration(
                          color: boardInk(i),
                          shape: BoxShape.circle,
                          border: Border.all(color: i == ink ? p.accent : p.line, width: 3),
                        ),
                      ),
                    ),
                  ),
                ),
            ],
          ),
          LiveSlider(
            label: 'Width',
            labelWidth: 48,
            unit: '',
            min: 1,
            max: 10,
            value: width * 1000,
            onChanged: (v) => onWidth(v / 1000),
          ),
        ],
      ),
    );
  }
}

/// What was just drawn on the pad. It fades, because the drawing itself is on the computer.
class InkTrail extends ChangeNotifier {
  final List<({Offset at, double width, DateTime when, bool first})> dots = [];
  bool _down = false;

  static const life = Duration(milliseconds: 1400);

  void add(Offset at, double pressure) {
    dots.add((at: at, width: 2 + pressure * 7, when: DateTime.now(), first: !_down));
    _down = true;
    notifyListeners();
  }

  void lift() => _down = false;

  /// Forgets old dots. False when nothing is left.
  bool age() {
    final old = DateTime.now().subtract(life);
    dots.removeWhere((d) => d.when.isBefore(old));
    notifyListeners();
    return dots.isNotEmpty;
  }
}

class PadPainter extends CustomPainter {
  PadPainter({
    required this.trail,
    required this.area,
    required this.corner,
    required this.ink,
    required this.drawTrail,
    required this.sample,
  }) : super(repaint: trail);

  final InkTrail trail;
  final Rect area;
  final Color corner;
  final Color ink;
  final bool drawTrail;
  final bool sample;

  @override
  void paint(Canvas canvas, Size size) {
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeCap = StrokeCap.round
      ..strokeWidth = 3
      ..color = corner;
    const l = 30.0;
    const r = Radius.circular(8);
    for (final (x, y, sx, sy) in [
      (area.left, area.top, 1.0, 1.0),
      (area.right, area.top, -1.0, 1.0),
      (area.left, area.bottom, 1.0, -1.0),
      (area.right, area.bottom, -1.0, -1.0),
    ]) {
      canvas.drawPath(
        Path()
          ..moveTo(x, y + l * sy)
          ..lineTo(x, y + 8 * sy)
          ..arcToPoint(Offset(x + 8 * sx, y), radius: r, clockwise: sx * sy > 0)
          ..lineTo(x + l * sx, y),
        paint,
      );
    }
    if (!drawTrail) return;
    if (sample && trail.dots.isEmpty) {
      Offset at(double x, double y) =>
          Offset(area.left + x * area.width, area.top + y * area.height);
      final a = at(0.26, 0.6);
      final m = at(0.5, 0.5);
      final e = at(0.75, 0.4);
      canvas.drawPath(
        Path()
          ..moveTo(a.dx, a.dy)
          ..quadraticBezierTo(at(0.42, 0.22).dx, at(0.42, 0.22).dy, m.dx, m.dy)
          ..quadraticBezierTo(at(0.58, 0.78).dx, at(0.58, 0.78).dy, e.dx, e.dy),
        paint
          ..color = ink
          ..strokeWidth = 5,
      );
      return;
    }
    final now = DateTime.now();
    for (var i = 1; i < trail.dots.length; i++) {
      final b = trail.dots[i];
      if (b.first) continue;
      final a = trail.dots[i - 1];
      final age = now.difference(b.when).inMilliseconds / InkTrail.life.inMilliseconds;
      Offset at(Offset o) => Offset(area.left + o.dx * area.width, area.top + o.dy * area.height);
      canvas.drawLine(
        at(a.at),
        at(b.at),
        paint
          ..strokeWidth = b.width
          ..color = ink.withValues(alpha: math.max(0, 1 - age)),
      );
    }
  }

  @override
  bool shouldRepaint(PadPainter old) =>
      old.area != area || old.drawTrail != drawTrail || old.ink != ink;
}

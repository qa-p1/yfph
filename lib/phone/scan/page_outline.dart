import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Where points of a picture land in a box that the picture fills.
class CoverFit {
  CoverFit(Size picture, this.box) {
    final p = picture.isEmpty ? box : picture;
    final k = box.width / p.width > box.height / p.height
        ? box.width / p.width
        : box.height / p.height;
    _shown = p * k;
  }

  final Size box;
  late final Size _shown;

  Offset get _start => Offset((box.width - _shown.width) / 2, (box.height - _shown.height) / 2);

  Offset toBox(double x, double y) => _start + Offset(x * _shown.width, y * _shown.height);

  /// From 0 to 1, and never outside of what is seen.
  Offset toPicture(Offset at) {
    final o = Offset(at.dx.clamp(0, box.width), at.dy.clamp(0, box.height)) - _start;
    return Offset(
      (o.dx / _shown.width).clamp(0, 1).toDouble(),
      (o.dy / _shown.height).clamp(0, 1).toDouble(),
    );
  }
}

/// The edges of the page on the camera's picture. With [onMoved], the corners can be dragged.
class PageOutline extends StatelessWidget {
  const PageOutline({super.key, required this.corners, required this.picture, this.onMoved});

  /// Eight numbers from 0 to 1.
  final List<double> corners;
  final Size picture;
  final void Function(List<double> corners, {required bool done})? onMoved;

  static const _names = ['Top left', 'Top right', 'Bottom right', 'Bottom left'];

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final fit = CoverFit(picture, box.biggest);
      final at = [for (var i = 0; i < 4; i++) fit.toBox(corners[i * 2], corners[i * 2 + 1])];
      final p = context.yf;
      final moved = onMoved;
      return Stack(
        children: [
          Positioned.fill(
            child: Semantics(
              label: 'The edges of the page',
              child: CustomPaint(painter: _Outline(at, p.accent)),
            ),
          ),
          if (moved != null)
            for (final (i, o) in at.indexed)
              Positioned(
                left: o.dx - YfSize.minTap / 2,
                top: o.dy - YfSize.minTap / 2,
                child: Semantics(
                  label: '${_names[i]} corner, drag to move',
                  child: GestureDetector(
                    behavior: HitTestBehavior.opaque,
                    onPanUpdate: (d) {
                      final to = fit.toPicture(
                        fit.toBox(corners[i * 2], corners[i * 2 + 1]) + d.delta,
                      );
                      moved(
                        [...corners]
                          ..[i * 2] = to.dx
                          ..[i * 2 + 1] = to.dy,
                        done: false,
                      );
                    },
                    onPanEnd: (_) => moved(corners, done: true),
                    child: SizedBox.square(
                      dimension: YfSize.minTap,
                      child: Center(
                        child: Container(
                          width: 22,
                          height: 22,
                          decoration: BoxDecoration(
                            shape: BoxShape.circle,
                            color: p.accent,
                            border: Border.all(color: p.onAccent, width: 3),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
        ],
      );
    },
  );
}

class _Outline extends CustomPainter {
  const _Outline(this.at, this.color);

  final List<Offset> at;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final path = Path()..addPolygon(at, true);
    canvas
      ..drawPath(path, Paint()..color = color.withValues(alpha: 0.16))
      ..drawPath(
        path,
        Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth = 4
          ..strokeJoin = StrokeJoin.round,
      );
  }

  @override
  bool shouldRepaint(_Outline old) => old.at != at || old.color != color;
}

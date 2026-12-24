import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/phone/scan/page_outline.dart';
import 'package:yfph/ui/finger.dart';

/// Fewer points for the same line: at most [most], evenly spread.
List<double> thin(List<Offset> line, {int most = 36}) {
  if (line.length < 3) return const [];
  final step = line.length <= most ? 1.0 : line.length / most;
  return [
    for (var i = 0.0; i < line.length; i += step) ...[
      double.parse(line[i.floor()].dx.toStringAsFixed(3)),
      double.parse(line[i.floor()].dy.toStringAsFixed(3)),
    ],
  ];
}

/// The area in which movement counts, on top of the picture. While [drawing], a finger draws it.
class AreaDraw extends StatefulWidget {
  const AreaDraw({
    super.key,
    required this.area,
    required this.picture,
    required this.drawing,
    required this.onDrawn,
  });

  /// x and y in turn, from 0 to 1.
  final List<double> area;
  final Size picture;
  final bool drawing;
  final ValueChanged<List<double>> onDrawn;

  @override
  State<AreaDraw> createState() => _AreaDrawState();
}

class _AreaDrawState extends State<AreaDraw> {
  final _line = <Offset>[];

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final fit = CoverFit(widget.picture, box.biggest);
      final a = widget.area;
      final shown = _line.isNotEmpty
          ? [for (final o in _line) fit.toBox(o.dx, o.dy)]
          : [for (var i = 0; i + 1 < a.length; i += 2) fit.toBox(a[i], a[i + 1])];
      final paint = CustomPaint(
        size: Size.infinite,
        painter: _AreaPainter(shown, context.yf.accent, closed: _line.isEmpty),
      );
      if (!widget.drawing) return IgnorePointer(child: paint);
      return Finger(
        onStart: (at) => setState(
          () => _line
            ..clear()
            ..add(fit.toPicture(at)),
        ),
        onMove: (e) => setState(() => _line.add(fit.toPicture(e.localPosition))),
        onEnd: () {
          final got = thin(_line);
          setState(_line.clear);
          if (got.length >= 6) widget.onDrawn(got);
        },
        child: paint,
      );
    },
  );
}

class _AreaPainter extends CustomPainter {
  const _AreaPainter(this.line, this.color, {required this.closed});

  final List<Offset> line;
  final Color color;
  final bool closed;

  @override
  void paint(Canvas canvas, Size size) {
    if (line.length < 2) return;
    final path = Path()..addPolygon(line, closed);
    canvas
      ..drawPath(path, Paint()..color = color.withValues(alpha: 0.14))
      ..drawPath(
        path,
        Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth = 3
          ..strokeJoin = StrokeJoin.round
          ..strokeCap = StrokeCap.round,
      );
  }

  @override
  bool shouldRepaint(_AreaPainter old) => true;
}

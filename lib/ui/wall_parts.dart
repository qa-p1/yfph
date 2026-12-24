import 'dart:math' as math;

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/ui/topic.dart';

/// The white rectangle that a camera looks for, on a page of this [size]. It stays clear of round
/// corners and of what is cut out for cameras.
Rect markOn(Size size, EdgeInsets cut) {
  final edge = size.shortestSide * 0.09;
  return Rect.fromLTRB(
    math.max(edge, cut.left),
    math.max(edge, cut.top),
    size.width - math.max(edge, cut.right),
    size.height - math.max(edge, cut.bottom),
  );
}

/// The mark of this device, for the photo that lines all of them up.
class MarkView extends StatelessWidget {
  const MarkView({super.key, required this.cells, required this.across});

  /// True is black.
  final List<bool> cells;
  final int across;

  @override
  Widget build(BuildContext context) => Semantics(
    label: 'A mark for the photo of all screens',
    child: CustomPaint(
      size: Size.infinite,
      painter: _MarkPainter(cells, across, MediaQuery.paddingOf(context)),
    ),
  );
}

class _MarkPainter extends CustomPainter {
  _MarkPainter(this.cells, this.across, this.cut);

  final List<bool> cells;
  final int across;
  final EdgeInsets cut;

  @override
  void paint(Canvas canvas, Size size) {
    // Real black and white, which a camera tells apart in any light.
    final black = Paint()..color = const HSVColor.fromAHSV(1, 0, 0, 0).toColor();
    final white = Paint()..color = const HSVColor.fromAHSV(1, 0, 0, 1).toColor();
    canvas.drawRect(Offset.zero & size, black);
    final r = markOn(size, cut);
    canvas.drawRect(r, white);
    if (across <= 0) return;
    final (w, h) = (r.width / across, r.height / across);
    for (var i = 0; i < cells.length; i++) {
      if (!cells[i]) continue;
      // A little larger, so that no bright line stays between two.
      canvas.drawRect(
        Rect.fromLTWH(r.left + i % across * w - 0.5, r.top + i ~/ across * h - 0.5, w + 1, h + 1),
        black,
      );
    }
  }

  @override
  bool shouldRepaint(_MarkPainter old) => old.cells != cells || old.cut != cut;
}

/// The part of the big picture that belongs to this device: larger than the page, and turned
/// against it when the device lies askew.
class WallPart extends StatelessWidget {
  const WallPart({super.key, required this.cut, required this.child});

  /// `across`, `down` and `angle` from the computer.
  final Map<String, Object?> cut;
  final Widget child;

  @override
  Widget build(BuildContext context) => ClipRect(
    child: LayoutBuilder(
      builder: (context, box) {
        final w = box.maxWidth * cut.num0('across', 1);
        final h = box.maxHeight * cut.num0('down', 1);
        return OverflowBox(
          maxWidth: w,
          maxHeight: h,
          minWidth: w,
          minHeight: h,
          child: Transform.rotate(angle: -cut.num0('angle') * math.pi / 180, child: child),
        );
      },
    ),
  );
}

/// How the devices stand, with one picture over all of them.
class WallMap extends StatelessWidget {
  const WallMap({super.key, required this.ratio, required this.tiles, this.me = ''});

  /// Width by height.
  final double ratio;
  final List<Map<String, Object?>> tiles;

  /// The id of this device.
  final String me;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return LayoutBuilder(
      builder: (context, box) {
        const most = 340.0;
        final shape = ratio > 0 ? ratio : 1.0;
        final w = math.min(box.maxWidth, most * shape);
        final wall = Size(w, w / shape);
        return Center(
          child: SizedBox.fromSize(
            size: wall,
            child: Stack(
              clipBehavior: Clip.none,
              children: [for (final t in tiles) _tile(context, p, wall, t)],
            ),
          ),
        );
      },
    );
  }

  Widget _tile(BuildContext context, YfPalette p, Size wall, Map<String, Object?> t) {
    final size = Size(t.num0('w') * wall.width, t.num0('h') * wall.width);
    final mid = Offset(t.num0('x') * wall.width, t.num0('y') * wall.height);
    final box = Rect.fromCenter(center: mid, width: size.width, height: size.height);
    final angle = t.num0('angle') * math.pi / 180;
    final line = (size.shortestSide * 0.06).clamp(2.0, 5.0);
    final corner = BorderRadius.circular((size.shortestSide * 0.15).clamp(4.0, 16.0));
    final mine = t.str('id') == me && me.isNotEmpty;
    return Positioned.fromRect(
      rect: box,
      child: Transform.rotate(
        angle: angle,
        child: Container(
          decoration: BoxDecoration(
            borderRadius: corner,
            border: Border.all(
              color: mine
                  ? p.accent
                  : p.isDark
                  ? p.inkFaint
                  : p.ink,
              width: line,
            ),
          ),
          child: ClipRRect(
            borderRadius: corner - BorderRadius.circular(line),
            child: Stack(
              fit: StackFit.expand,
              children: [
                CustomPaint(
                  painter: _Beach(wall: wall, middle: mid, angle: angle),
                ),
                Align(
                  alignment: Alignment.bottomLeft,
                  child: Padding(
                    padding: const EdgeInsets.all(YfSpace.xs + 2),
                    child: FittedBox(
                      fit: BoxFit.scaleDown,
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                          horizontal: YfSpace.s,
                          vertical: YfSpace.xs,
                        ),
                        decoration: BoxDecoration(
                          color: YfSwatch.night.color,
                          borderRadius: BorderRadius.circular(YfRadii.pill),
                        ),
                        child: Text(
                          t.str('name'),
                          style: YfType.small.copyWith(color: YfSwatch.night.on),
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// A beach that shows how one picture spreads over all devices.
class BeachPicture extends StatelessWidget {
  const BeachPicture({super.key});

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) => CustomPaint(
      size: box.biggest,
      painter: _Beach(wall: box.biggest, middle: box.biggest.center(Offset.zero), angle: 0),
    ),
  );
}

class _Beach extends CustomPainter {
  _Beach({required this.wall, required this.middle, required this.angle});

  final Size wall;
  final Offset middle;
  final double angle;

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..clipRect(Offset.zero & size)
      ..translate(size.width / 2, size.height / 2)
      ..rotate(-angle)
      ..translate(-middle.dx, -middle.dy);
    // Drawn for 400 by 380 points, and filling the wall.
    final s = math.max(wall.width / 400, wall.height / 380);
    canvas
      ..translate((wall.width - 400 * s) / 2, (wall.height - 380 * s) / 2)
      ..scale(s);
    Paint c(Color c) => Paint()..color = c;
    final sky = Color.lerp(YfSwatch.mist.color, YfSwatch.pine.color, 0.18)!;
    final sea = Color.lerp(YfSwatch.cobalt.color, YfSwatch.pine.color, 0.62)!;
    final sand = Color.lerp(YfSwatch.apricot.color, YfSwatch.sun.color, 0.45)!;
    canvas
      ..drawRect(const Rect.fromLTRB(-400, -400, 800, 800), c(sky))
      ..drawCircle(const Offset(310, 60), 42, c(YfSwatch.sun.color))
      ..drawPath(
        Path()
          ..moveTo(40, 200)
          ..quadraticBezierTo(70, 140, 120, 200)
          ..close(),
        c(YfSwatch.pine.color),
      )
      ..drawRect(const Rect.fromLTRB(-400, 200, 800, 800), c(sea))
      ..drawPath(
        Path()
          ..moveTo(-400, 360)
          ..lineTo(0, 320)
          ..quadraticBezierTo(200, 280, 400, 330)
          ..lineTo(800, 380)
          ..lineTo(800, 800)
          ..lineTo(-400, 800)
          ..close(),
        c(sand),
      );
  }

  @override
  bool shouldRepaint(_Beach old) => old.wall != wall || old.middle != middle || old.angle != angle;
}

/// The colour of a lamp. 0 is as white as noon, 100 as warm as a candle.
Color lampColor(double warmth) {
  // The colour of something that glows this hot, by the well-known curve of Tanner Helland.
  final t = (6500 - warmth.clamp(0, 100) * 45) / 100;
  double part(double v) => (v / 255).clamp(0, 1).toDouble();
  return Color.from(
    alpha: 1,
    red: 1,
    green: part(99.4708 * math.log(t) - 161.1196),
    blue: t <= 19 ? 0 : part(138.5177 * math.log(t - 10) - 305.0448),
  );
}

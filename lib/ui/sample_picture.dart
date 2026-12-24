import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// A drawn person in a room, for pages shown with made-up devices.
class SamplePicture extends StatelessWidget {
  const SamplePicture({super.key, this.framed = false});

  /// With the corners that show a face being followed.
  final bool framed;

  @override
  Widget build(BuildContext context) => CustomPaint(
    painter: _PersonPainter(framed ? context.yf.accent : null),
    child: const SizedBox.expand(),
  );
}

class _PersonPainter extends CustomPainter {
  const _PersonPainter(this.frame);

  final Color? frame;

  @override
  void paint(Canvas canvas, Size size) {
    // The person is 400 by 600; the room goes on to the sides.
    final wide = size.width > size.height;
    final k = wide
        ? size.height / 470
        : size.width / 400 > size.height / 600
        ? size.width / 400
        : size.height / 600;
    canvas
      ..clipRect(Offset.zero & size)
      ..translate((size.width - 400 * k) / 2, wide ? -110 * k : (size.height - 600 * k) / 2)
      ..scale(k);
    final night = YfSwatch.night.color;
    Color mix(YfSwatch s, double dark) => Color.lerp(s.color, night, dark)!;
    Color pale(YfSwatch s, double light) => Color.lerp(s.color, Colors.white, light)!;
    Paint fill(Color c) => Paint()..color = c;
    Paint line(Color c, double w) => Paint()
      ..color = c
      ..style = PaintingStyle.stroke
      ..strokeWidth = w
      ..strokeCap = StrokeCap.round;
    RRect box(double x, double y, double w, double h, double r) =>
        RRect.fromRectAndRadius(Rect.fromLTWH(x, y, w, h), Radius.circular(r));
    // How far things on the wall move out in a wide room.
    final side = wide ? 130.0 : 0.0;
    final up = wide ? 60.0 : 0.0;
    final wood = mix(YfSwatch.apricot, .55);
    canvas
      ..drawRect(const Rect.fromLTWH(-2000, 0, 4400, 600), fill(mix(YfSwatch.mist, .74)))
      ..drawRect(const Rect.fromLTWH(-2000, 430, 4400, 170), fill(mix(YfSwatch.mist, .86)))
      ..save()
      ..translate(-side, up)
      ..drawRRect(box(34, 70, 120, 150, 8), fill(mix(YfSwatch.mist, .3)))
      ..drawPath(
        Path()
          ..moveTo(34, 190)
          ..lineTo(80, 140)
          ..lineTo(110, 170)
          ..lineTo(130, 150)
          ..lineTo(154, 180)
          ..lineTo(154, 212)
          ..quadraticBezierTo(154, 220, 146, 220)
          ..lineTo(42, 220)
          ..quadraticBezierTo(34, 220, 34, 212),
        fill(Color.lerp(mix(YfSwatch.mist, .45), YfSwatch.cobalt.color, .2)!),
      )
      ..restore()
      ..save()
      ..translate(side, up)
      ..drawRRect(box(250, 110, 130, 10, 3), fill(wood))
      ..drawRRect(box(262, 58, 14, 52, 2), fill(mix(YfSwatch.apricot, .1)))
      ..drawRRect(box(279, 66, 12, 44, 2), fill(pale(YfSwatch.sun, .6)))
      ..drawRRect(box(294, 52, 16, 58, 2), fill(mix(YfSwatch.pine, .1)))
      ..drawRRect(box(313, 70, 12, 40, 2), fill(YfSwatch.brick.color))
      ..drawCircle(const Offset(352, 90), 20, fill(YfSwatch.sun.color))
      ..restore();
    final skin = mix(YfSwatch.apricot, .18);
    canvas
      ..drawPath(
        Path()
          ..moveTo(60, 600)
          ..quadraticBezierTo(62, 440, 150, 418)
          ..lineTo(250, 418)
          ..quadraticBezierTo(338, 440, 340, 600),
        fill(pale(YfSwatch.cobalt, .9)),
      )
      ..drawPath(
        Path()
          ..moveTo(168, 360)
          ..lineTo(232, 360)
          ..lineTo(232, 424)
          ..quadraticBezierTo(200, 452, 168, 424),
        fill(mix(YfSwatch.apricot, .3)),
      )
      ..drawPath(
        Path()
          ..moveTo(132, 262)
          ..quadraticBezierTo(132, 180, 200, 180)
          ..quadraticBezierTo(268, 180, 268, 262)
          ..quadraticBezierTo(268, 340, 238, 372)
          ..quadraticBezierTo(200, 402, 162, 372)
          ..quadraticBezierTo(132, 340, 132, 262),
        fill(skin),
      )
      ..drawPath(
        Path()
          ..moveTo(122, 280)
          ..quadraticBezierTo(108, 150, 200, 146)
          ..quadraticBezierTo(292, 150, 278, 280)
          ..quadraticBezierTo(270, 236, 246, 222)
          ..quadraticBezierTo(206, 236, 160, 220)
          ..quadraticBezierTo(132, 240, 122, 280),
        fill(night),
      )
      ..drawCircle(const Offset(172, 276), 6, fill(night))
      ..drawCircle(const Offset(228, 276), 6, fill(night));
    for (final x in const [160.0, 216.0]) {
      canvas.drawPath(
        Path()
          ..moveTo(x, 256)
          ..relativeQuadraticBezierTo(12, -8, 24, 0),
        line(night, 5),
      );
    }
    canvas
      ..drawPath(
        Path()
          ..moveTo(200, 284)
          ..relativeQuadraticBezierTo(-6, 22, 4, 24),
        line(mix(YfSwatch.apricot, .4), 3),
      )
      ..drawPath(
        Path()
          ..moveTo(176, 330)
          ..relativeQuadraticBezierTo(24, 20, 48, 0),
        line(mix(YfSwatch.brick, .4), 5),
      );
    if (frame case final c?) {
      const f = Rect.fromLTRB(104, 128, 296, 410);
      const l = 26.0;
      canvas.drawPath(
        Path()
          ..moveTo(f.left, f.top + l)
          ..lineTo(f.left, f.top)
          ..lineTo(f.left + l, f.top)
          ..moveTo(f.right - l, f.top)
          ..lineTo(f.right, f.top)
          ..lineTo(f.right, f.top + l)
          ..moveTo(f.left, f.bottom - l)
          ..lineTo(f.left, f.bottom)
          ..lineTo(f.left + l, f.bottom)
          ..moveTo(f.right - l, f.bottom)
          ..lineTo(f.right, f.bottom)
          ..lineTo(f.right, f.bottom - l),
        line(c, 4),
      );
    }
  }

  @override
  bool shouldRepaint(_PersonPainter old) => old.frame != frame;
}

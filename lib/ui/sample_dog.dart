import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// A drawn dog asleep in its basket at night, for pages shown with made-up devices.
class SampleDog extends StatelessWidget {
  const SampleDog({super.key});

  @override
  Widget build(BuildContext context) =>
      const CustomPaint(painter: _DogPainter(), child: SizedBox.expand());
}

class _DogPainter extends CustomPainter {
  const _DogPainter();

  @override
  void paint(Canvas canvas, Size size) {
    // The picture is 400 by 600.
    final k = size.width / 400 > size.height / 600 ? size.width / 400 : size.height / 600;
    canvas
      ..clipRect(Offset.zero & size)
      ..translate((size.width - 400 * k) / 2, (size.height - 600 * k) / 2)
      ..scale(k);
    final night = YfSwatch.night.color;
    Color mix(YfSwatch s, double k) => Color.lerp(s.color, night, k)!;
    Paint fill(Color c) => Paint()..color = c;
    Paint line(Color c, double w) => Paint()
      ..color = c
      ..style = PaintingStyle.stroke
      ..strokeWidth = w
      ..strokeCap = StrokeCap.round;
    canvas
      ..drawRect(const Rect.fromLTWH(0, 0, 400, 600), fill(mix(YfSwatch.mist, .78)))
      ..drawRect(const Rect.fromLTWH(0, 300, 400, 300), fill(mix(YfSwatch.apricot, .7)))
      ..drawRRect(
        RRect.fromRectAndRadius(const Rect.fromLTWH(40, 140, 120, 120), const Radius.circular(8)),
        fill(mix(YfSwatch.cobalt, .85)),
      )
      ..drawCircle(
        const Offset(130, 168),
        12,
        fill(Color.lerp(YfSwatch.sun.color, Colors.white, .6)!),
      )
      ..translate(0, -105);
    final fur = mix(YfSwatch.apricot, .14);
    final dark = mix(YfSwatch.apricot, .8);
    canvas
      ..drawPath(
        Path()
          ..moveTo(70, 450)
          ..quadraticBezierTo(200, 400, 330, 450)
          ..quadraticBezierTo(340, 520, 200, 524)
          ..quadraticBezierTo(60, 520, 70, 450),
        fill(Color.lerp(YfSwatch.brick.color, Colors.white, .1)!),
      )
      ..drawPath(
        Path()
          ..moveTo(110, 440)
          ..quadraticBezierTo(130, 380, 220, 392)
          ..quadraticBezierTo(300, 398, 296, 444)
          ..quadraticBezierTo(280, 482, 200, 480)
          ..quadraticBezierTo(110, 482, 110, 440),
        fill(fur),
      )
      ..drawPath(
        Path()
          ..moveTo(292, 440)
          ..relativeQuadraticBezierTo(30, -6, 24, -34),
        line(fur, 14),
      )
      ..drawPath(
        Path()
          ..moveTo(106, 430)
          ..quadraticBezierTo(92, 396, 122, 390)
          ..quadraticBezierTo(162, 384, 168, 426)
          ..quadraticBezierTo(160, 462, 128, 458)
          ..quadraticBezierTo(110, 452, 106, 430),
        fill(Color.lerp(fur, Colors.white, .14)!),
      )
      ..drawPath(
        Path()
          ..moveTo(118, 396)
          ..quadraticBezierTo(104, 420, 98, 440)
          ..quadraticBezierTo(112, 442, 128, 414)
          ..close(),
        fill(mix(YfSwatch.apricot, .42)),
      )
      ..drawPath(
        Path()
          ..moveTo(124, 424)
          ..relativeQuadraticBezierTo(8, 6, 14, 0),
        line(dark, 4),
      )
      ..drawCircle(const Offset(108, 434), 5, fill(dark));
  }

  @override
  bool shouldRepaint(_DogPainter old) => false;
}

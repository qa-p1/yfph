import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';

/// A code that phones can scan, always dark on light.
class LinkCode extends StatelessWidget {
  const LinkCode(this.link, {super.key, required this.label, this.size = 220});

  final String link;
  final String label;
  final double size;

  @override
  Widget build(BuildContext context) {
    final light = YfBrand.yfph.light;
    return Semantics(
      label: label,
      child: Container(
        padding: const EdgeInsets.all(YfSpace.l),
        decoration: BoxDecoration(
          color: light.surface,
          borderRadius: BorderRadius.circular(YfRadii.picture),
        ),
        child: CodePicture(link, size: size, color: light.ink),
      ),
    );
  }
}

/// The bare squares of a code, at most [size] wide.
class CodePicture extends StatefulWidget {
  const CodePicture(this.data, {super.key, required this.size, required this.color});

  final String data;
  final double size;
  final Color color;

  @override
  State<CodePicture> createState() => _CodePictureState();
}

class _CodePictureState extends State<CodePicture> {
  late QrImage _code = _make();

  QrImage _make() =>
      QrImage(QrCode.fromData(data: widget.data, errorCorrectLevel: QrErrorCorrectLevel.L));

  @override
  void didUpdateWidget(CodePicture old) {
    super.didUpdateWidget(old);
    if (old.data != widget.data) _code = _make();
  }

  @override
  Widget build(BuildContext context) => ConstrainedBox(
    constraints: BoxConstraints(maxWidth: widget.size, maxHeight: widget.size),
    child: AspectRatio(
      aspectRatio: 1,
      child: CustomPaint(
        painter: _Squares(_code, widget.color, MediaQuery.devicePixelRatioOf(context)),
      ),
    ),
  );
}

/// All squares are one shape with edges on whole pixels, so that no thin lines show between them.
class _Squares extends CustomPainter {
  _Squares(this.code, this.color, this.pixels);

  final QrImage code;
  final Color color;
  final double pixels;

  @override
  void paint(Canvas canvas, Size size) {
    final n = code.moduleCount;
    double edge(int i) => (i * size.width * pixels / n).roundToDouble() / pixels;
    final shape = Path();
    for (var y = 0; y < n; y++) {
      for (var x = 0; x < n; x++) {
        if (!code.isDark(y, x)) continue;
        final from = x;
        while (x + 1 < n && code.isDark(y, x + 1)) {
          x++;
        }
        shape.addRect(Rect.fromLTRB(edge(from), edge(y), edge(x + 1), edge(y + 1)));
      }
    }
    canvas.drawPath(shape, Paint()..color = color);
  }

  @override
  bool shouldRepaint(_Squares old) =>
      old.code != code || old.color != color || old.pixels != pixels;
}

/// The code that pairs a device.
class QrCard extends StatelessWidget {
  const QrCard({super.key, required this.offer, this.size = 220, this.label = 'Pairing QR code'});

  final PairOffer offer;
  final double size;
  final String label;

  @override
  Widget build(BuildContext context) =>
      LinkCode(offer.link, size: size, label: '$label. Code ${offer.code}');
}

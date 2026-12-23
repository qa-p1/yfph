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
        child: QrImageView(
          data: link,
          size: size,
          padding: EdgeInsets.zero,
          eyeStyle: QrEyeStyle(eyeShape: QrEyeShape.square, color: light.ink),
          dataModuleStyle: QrDataModuleStyle(
            dataModuleShape: QrDataModuleShape.square,
            color: light.ink,
          ),
        ),
      ),
    );
  }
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

import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';

/// Displays a high-contrast scannable QR code on a light tile regardless of dark mode.
class QrCard extends StatelessWidget {
  const QrCard({super.key, required this.offer, this.size = 220, this.label = 'Pairing QR code'});

  final PairOffer offer;
  final double size;
  final String label;

  @override
  Widget build(BuildContext context) {
    final light = YfBrand.yfph.light;
    return Semantics(
      label: '$label. Code ${offer.code}',
      child: Container(
        padding: const EdgeInsets.all(YfSpace.l),
        decoration: BoxDecoration(
          color: light.surface,
          borderRadius: BorderRadius.circular(YfRadii.picture),
        ),
        child: QrImageView(
          data: offer.link,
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

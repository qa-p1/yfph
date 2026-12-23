import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// A phone's screen for `YFPH_FAKE=1` and screenshots, where no phone is there.
class SamplePhone extends StatelessWidget {
  const SamplePhone({super.key});

  static const _apps = [
    (Ph.phone, YfSwatch.pine),
    (Ph.chatCircle, YfSwatch.cobalt),
    (Ph.camera, YfSwatch.brick),
    (Ph.musicNotes, YfSwatch.night),
    (Ph.mapPin, YfSwatch.apricot),
    (Ph.calendarDots, YfSwatch.plum),
    (Ph.gearSix, YfSwatch.mist),
    (Ph.images, YfSwatch.pine),
  ];

  @override
  Widget build(BuildContext context) => FittedBox(
    fit: BoxFit.fill,
    child: SizedBox(
      width: 252,
      height: 546,
      child: ColoredBox(
        color: YfBrand.yfph.light.accentText,
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.l),
          child: Column(
            children: [
              const SizedBox(height: YfSpace.l),
              Text('21:47', style: YfType.display.copyWith(color: YfSwatch.cobalt.on)),
              Text('Tuesday', style: YfType.body.copyWith(color: YfSwatch.cobalt.on)),
              const Spacer(),
              Wrap(
                spacing: YfSpace.s,
                runSpacing: YfSpace.s,
                children: [
                  for (final (icon, tone) in _apps)
                    Container(
                      width: 48,
                      height: 48,
                      decoration: BoxDecoration(
                        color: tone.color,
                        borderRadius: BorderRadius.circular(YfRadii.chip),
                      ),
                      child: Icon(icon, color: tone.on),
                    ),
                ],
              ),
            ],
          ),
        ),
      ),
    ),
  );
}

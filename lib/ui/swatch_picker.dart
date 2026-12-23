import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// One of the eight fixed colours, for things a person colours.
class SwatchPicker extends StatelessWidget {
  const SwatchPicker({super.key, required this.value, required this.onChanged});

  final String value;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) => Wrap(
    spacing: YfSpace.s,
    runSpacing: YfSpace.s,
    children: [
      for (final s in YfSwatch.values)
        DecoratedBox(
          position: DecorationPosition.foreground,
          // The darkest one would not be seen on a dark page.
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(YfRadii.chip),
            border: Border.all(color: context.yf.line),
          ),
          child: YfPress(
            onTap: () => onChanged(s.name),
            selected: s.name == value,
            label: 'Colour ${s.name}',
            color: s.color,
            radius: YfRadii.chip,
            child: SizedBox.square(
              dimension: YfSize.minTap,
              child: s.name == value ? Icon(Ph.check, color: s.on, size: 20) : null,
            ),
          ),
        ),
    ],
  );
}

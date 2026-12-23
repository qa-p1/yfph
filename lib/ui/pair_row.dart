import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Things side by side, or below each other when the screen is small or the text is big.
class PairRow extends StatelessWidget {
  const PairRow(this.children, {super.key, this.min = 150});

  final List<Widget> children;

  /// The least width of one thing, at normal text size.
  final double min;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final each = MediaQuery.textScalerOf(context).scale(min);
      if (box.maxWidth < each * children.length) {
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.cards,
          children: children,
        );
      }
      return Row(
        spacing: YfSpace.cards,
        children: [for (final c in children) Expanded(child: c)],
      );
    },
  );
}

/// A page that is dark in both modes, because it is about cameras or used in the dark.
class DarkPage extends StatelessWidget {
  const DarkPage({super.key, required this.builder});

  final WidgetBuilder builder;

  @override
  Widget build(BuildContext context) => Theme(
    data: yfTheme(YfBrand.yfph.dark),
    child: Builder(builder: builder),
  );
}

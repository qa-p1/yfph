import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/roles.dart';

/// Renders a page of [DeckButton] tiles in a responsive grid shared by Deck and PCDeck.
class DeckGrid extends StatelessWidget {
  const DeckGrid({
    super.key,
    required this.buttons,
    required this.onTap,
    this.onLongPress,
    this.onAdd,
    this.columns = 4,
    this.selectedId,
    this.tileHeight = 96,
  });

  final List<DeckButton> buttons;
  final ValueChanged<DeckButton> onTap;
  final ValueChanged<DeckButton>? onLongPress;
  final VoidCallback? onAdd;
  final int columns;
  final String? selectedId;
  final double tileHeight;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final total = buttons.length + (onAdd != null ? 1 : 0);
    return GridView.builder(
      shrinkWrap: true,
      physics: const NeverScrollableScrollPhysics(),
      itemCount: total,
      gridDelegate: SliverGridDelegateWithFixedCrossAxisCount(
        crossAxisCount: columns,
        crossAxisSpacing: YfSpace.cards,
        mainAxisSpacing: YfSpace.cards,
        mainAxisExtent: tileHeight,
      ),
      itemBuilder: (context, index) {
        if (index == buttons.length) {
          return YfTile(
            label: 'Add',
            icon: Ph.plus,
            color: p.surface,
            onColor: p.ink,
            height: tileHeight,
            onTap: onAdd,
          );
        }
        final b = buttons[index];
        final swatch = swatchByName(b.color);
        final isSelected = selectedId == b.id;
        final tile = YfTile(
          label: b.label,
          icon: iconByName(b.icon),
          color: swatch.color,
          onColor: swatch.on,
          corner: b.folder != null ? '${b.folder!.length}' : null,
          height: tileHeight,
          selected: isSelected,
          onTap: () => onTap(b),
          onLongPress: onLongPress == null ? null : () => onLongPress!(b),
        );
        if (!isSelected) return tile;
        return Container(
          decoration: BoxDecoration(
            borderRadius: BorderRadius.circular(YfRadii.card),
            border: Border.all(color: p.accent, width: 2),
          ),
          child: tile,
        );
      },
    );
  }
}

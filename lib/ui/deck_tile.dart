import 'dart:convert';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/roles.dart';

final _pictures = <String, Uint8List>{};

/// The bytes of a picture that is kept as text.
Uint8List? _pictureOf(String? s) {
  if (s == null || s.isEmpty) return null;
  try {
    return _pictures[s] ??= base64Decode(s);
  } on FormatException {
    return null;
  }
}

/// One button of the deck, on the phone and on the computer. Always on a dark page.
class DeckTile extends StatelessWidget {
  const DeckTile({
    super.key,
    required this.button,
    this.on = false,
    this.corner = '',
    this.selected = false,
    this.onTap,
    this.onLongPress,
    this.onSlide,
    this.label,
  });

  final DeckButton button;

  /// Shows the second face, if the button has one.
  final bool on;

  /// What stands in the corner, like `64%`.
  final String corner;
  final bool selected;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;

  /// How far a finger slid up, as a part of the tile. Only for the volume button.
  final ValueChanged<double>? onSlide;

  /// Said by screen readers instead of the name.
  final String? label;

  @override
  Widget build(BuildContext context) {
    final p = YfBrand.yfph.dark;
    final alt = on ? button.alt : null;
    final color = alt?.color ?? button.color;
    final plain = color == 'night' || color.isEmpty;
    final swatch = swatchByName(color);
    final (bg, fg) = plain ? (p.raised, p.ink) : (swatch.color, swatch.on);
    final picture = _pictureOf(alt == null ? button.picture : alt.picture);
    final text = alt?.label ?? button.label;
    final small = button.folder != null && corner.isEmpty ? '${button.folder!.length}' : corner;
    final tile = YfPress(
      onTap: onTap,
      onLongPress: onLongPress,
      radius: YfRadii.card,
      color: bg,
      haptic: true,
      selected: selected,
      label: [label ?? text, small].where((s) => s.isNotEmpty).join(', '),
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.2,
        child: Container(
          foregroundDecoration: selected
              ? BoxDecoration(
                  border: Border.all(color: p.accent, width: 3),
                  borderRadius: BorderRadius.circular(YfRadii.card),
                )
              : null,
          decoration: picture == null
              ? null
              : BoxDecoration(
                  borderRadius: BorderRadius.circular(YfRadii.card),
                  image: DecorationImage(image: MemoryImage(picture), fit: BoxFit.cover),
                ),
          padding: const EdgeInsets.all(11),
          child: picture != null
              ? const SizedBox.expand()
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Icon(iconByName(alt?.icon ?? button.icon), size: 24, color: fg),
                        Expanded(
                          child: FittedBox(
                            fit: BoxFit.scaleDown,
                            alignment: Alignment.topRight,
                            child: Text(small, style: YfType.numberSmall.copyWith(color: fg)),
                          ),
                        ),
                      ],
                    ),
                    Expanded(
                      child: Align(
                        alignment: Alignment.bottomLeft,
                        child: Text(
                          text,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: YfType.small.copyWith(color: fg),
                        ),
                      ),
                    ),
                  ],
                ),
        ),
      ),
    );
    final slide = onSlide;
    if (slide == null) return tile;
    return LayoutBuilder(
      builder: (context, box) => GestureDetector(
        onVerticalDragUpdate: (d) => slide(-d.delta.dy / (box.maxHeight * 1.6)),
        child: tile,
      ),
    );
  }
}

/// The tile that adds a button.
class AddTile extends StatelessWidget {
  const AddTile({super.key, required this.onTap});

  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => DeckTile(
    label: 'Add a button',
    button: const DeckButton(id: '', label: 'Add', icon: 'plus', color: 'night'),
    onTap: onTap,
  );
}

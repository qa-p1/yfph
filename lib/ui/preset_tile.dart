import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/roles.dart';

/// A coloured preset tile shown in Home's horizontal strip and PCHome's preset bar.
class PresetTile extends StatelessWidget {
  const PresetTile({
    super.key,
    required this.preset,
    required this.running,
    required this.onTap,
    this.onLongPress,
    this.width = 136,
    this.height = 112,
  });

  final Preset preset;
  final bool running;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final double? width;
  final double height;

  @override
  Widget build(BuildContext context) {
    final swatch = swatchByName(preset.color);
    final detail = preset.roles.isEmpty
        ? null
        : preset.roles.take(3).map((r) => roleMetas[r.role]?.title ?? r.role.wire).join(', ');
    final tile = YfTile(
      label: preset.name,
      detail: detail,
      icon: iconByName(preset.icon),
      color: swatch.color,
      onColor: swatch.on,
      corner: running ? 'On' : null,
      selected: running,
      height: height,
      onTap: onTap,
      onLongPress: onLongPress,
    );
    if (width == null) return tile;
    return SizedBox(width: width, child: tile);
  }
}

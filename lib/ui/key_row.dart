import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

@immutable
class KeyItem {
  const KeyItem({required this.id, required this.label, this.icon, this.hidCode});

  final String id;
  final String label;
  final IconData? icon;
  final int? hidCode;
}

/// A horizontal row of tactile special keys (Esc, Tab, Ctrl, Alt, Win/Cmd, Del, etc.)
/// with active/locked state support and 44px minimum touch targets.
class KeyRow extends StatelessWidget {
  const KeyRow({
    super.key,
    required this.keys,
    this.active = const {},
    this.locked = const {},
    required this.onTap,
    this.onLongPress,
  });

  final List<KeyItem> keys;
  final Set<String> active;
  final Set<String> locked;
  final ValueChanged<KeyItem> onTap;
  final ValueChanged<KeyItem>? onLongPress;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Row(
      spacing: YfSpace.xs,
      children: [
        for (final k in keys)
          Expanded(
            child: Builder(
              builder: (context) {
                final isLocked = locked.contains(k.id);
                final isOn = isLocked || active.contains(k.id);
                final bg = isOn ? p.accent : p.surface;
                final fg = isOn ? p.onAccent : p.ink;
                return YfPress(
                  onTap: () => onTap(k),
                  onLongPress: onLongPress == null ? null : () => onLongPress!(k),
                  radius: YfRadii.chip,
                  color: bg,
                  selected: isOn,
                  haptic: true,
                  label: isLocked ? '${k.label}, locked' : k.label,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: YfSize.minTap),
                    child: Center(
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: YfSpace.xs),
                        child: FittedBox(
                          fit: BoxFit.scaleDown,
                          child: k.icon != null
                              ? Icon(k.icon, size: 18, color: fg)
                              : Text(
                                  k.label,
                                  maxLines: 1,
                                  style: YfType.strong.copyWith(color: fg),
                                ),
                        ),
                      ),
                    ),
                  ),
                );
              },
            ),
          ),
      ],
    );
  }
}

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Compact shrink-wrapping button safe inside unbounded rows (`YfTopBar.actions`,
/// `YfRow.trailing`, `Wrap`) while maintaining 44px touch target height.
class InlineButton extends StatelessWidget {
  const InlineButton({
    super.key,
    required this.label,
    required this.onTap,
    this.icon,
    this.primary = false,
    this.danger = false,
    this.onPage = false,
  });

  final String label;
  final VoidCallback? onTap;
  final IconData? icon;
  final bool primary;
  final bool danger;
  final bool onPage;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final bg = primary
        ? p.accent
        : danger
        ? p.warnSoft
        : (onPage ? p.surface : p.raised);
    final fg = primary
        ? p.onAccent
        : danger
        ? p.warn
        : p.ink;

    return YfPress(
      onTap: onTap,
      radius: YfRadii.chip,
      color: bg,
      haptic: true,
      label: label,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: YfSize.minTap),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: YfSpace.l, vertical: YfSpace.s),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            spacing: YfSpace.s,
            children: [
              if (icon != null) Icon(icon, size: 18, color: fg),
              Flexible(
                child: Text(label, style: YfType.strong.copyWith(color: fg)),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

import 'package:material_ui/material_ui.dart';

import 'palette.dart';
import 'press.dart';
import 'tokens.dart';
import 'type.dart';

/// The one loud button on a screen. Its label sits left, a detail sits right.
class YfPrimaryButton extends StatelessWidget {
  const YfPrimaryButton({
    super.key,
    required this.label,
    required this.onTap,
    this.trailing,
    this.icon,
    this.busy = false,
  });

  final String label;
  final VoidCallback? onTap;
  final String? trailing;
  final IconData? icon;

  /// Swaps the icon for a spinner and ignores taps.
  final bool busy;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final enabled = onTap != null || busy;
    final fg = enabled ? p.onAccent : p.inkSoft;
    return YfPress(
      onTap: busy ? null : onTap,
      color: enabled ? p.accent : p.line,
      haptic: true,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: YfSize.primary),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 22, vertical: 10),
          child: Row(
            children: [
              if (busy) ...[
                SizedBox.square(
                  dimension: 18,
                  child: CircularProgressIndicator(strokeWidth: 2.4, color: fg),
                ),
                const SizedBox(width: 12),
              ] else if (icon != null) ...[
                Icon(icon, size: 20, color: fg),
                const SizedBox(width: 10),
              ],
              Expanded(
                child: Text(label, style: YfType.strong.copyWith(color: fg, fontSize: 16)),
              ),
              if (trailing != null)
                Text(trailing!, style: YfType.numberSmall.copyWith(color: fg, fontSize: 14)),
            ],
          ),
        ),
      ),
    );
  }
}

/// Everything that isn't the one loud button.
class YfQuietButton extends StatelessWidget {
  const YfQuietButton({
    super.key,
    required this.label,
    required this.onTap,
    this.icon,
    this.expand = true,
    this.onPage = false,
    this.danger = false,
  });

  final String label;
  final VoidCallback? onTap;
  final IconData? icon;
  final bool expand;

  /// Set when the button sits on the page itself and not inside a card.
  final bool onPage;

  /// Stop, delete, remove.
  final bool danger;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final fg = onTap == null
        ? p.inkSoft
        : danger
        ? p.warn
        : p.ink;
    return YfPress(
      onTap: onTap,
      radius: YfRadii.quiet,
      color: danger
          ? p.warnSoft
          : onPage
          ? p.surface
          : p.raised,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: YfSize.quiet),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
          child: Row(
            mainAxisSize: expand ? MainAxisSize.max : MainAxisSize.min,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              if (icon != null) ...[Icon(icon, size: 18, color: fg), const SizedBox(width: 8)],
              Flexible(
                child: Text(
                  label,
                  textAlign: TextAlign.center,
                  style: YfType.strong.copyWith(color: fg),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// A round button that is only an icon. [label] is its tooltip and what a
/// screen reader says.
class YfIconButton extends StatelessWidget {
  const YfIconButton({
    super.key,
    required this.icon,
    required this.label,
    required this.onTap,
    this.filled = false,
    this.size = YfSize.minTap,
    this.color,
    this.iconColor,
  });

  final IconData icon;
  final String label;
  final VoidCallback? onTap;
  final bool filled;
  final double size;
  final Color? color;
  final Color? iconColor;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Tooltip(
      message: label,
      excludeFromSemantics: true,
      child: YfPress(
        onTap: onTap,
        radius: size / 2,
        label: label,
        color: color ?? (filled ? p.accent : null),
        child: SizedBox.square(
          dimension: size,
          child: Icon(
            icon,
            size: size * 0.48,
            color:
                iconColor ??
                (filled
                    ? p.onAccent
                    : onTap == null
                    ? p.inkFaint
                    : p.ink),
          ),
        ),
      ),
    );
  }
}

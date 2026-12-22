import 'package:material_ui/material_ui.dart';

import 'icons.dart';
import 'palette.dart';
import 'press.dart';
import 'tide.dart';
import 'tokens.dart';
import 'type.dart';

/// A solid card. Give it [onTap] to make the whole card one button, and
/// [progress] to fill it with the tide.
class YfCard extends StatelessWidget {
  const YfCard({
    super.key,
    required this.child,
    this.onTap,
    this.padding = const EdgeInsets.all(YfSpace.l),
    this.color,
    this.progress,
    this.active = true,
    this.radius = YfRadii.card,
  });

  /// A card of rows with the family's spacing.
  factory YfCard.rows(List<Widget> children, {Key? key, double gap = YfSpace.s}) => YfCard(
    key: key,
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      spacing: gap,
      children: children,
    ),
  );

  final Widget child;
  final VoidCallback? onTap;
  final EdgeInsets padding;
  final Color? color;

  /// 0 to 1. Null shows no tide.
  final double? progress;
  final bool active;
  final double radius;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    Widget body = Padding(padding: padding, child: child);
    if (progress != null) body = YfTide(fraction: progress, active: active, child: body);
    if (onTap != null) {
      return YfPress(onTap: onTap, radius: radius, color: color ?? p.surface, child: body);
    }
    return Material(
      color: color ?? p.surface,
      borderRadius: BorderRadius.circular(radius),
      clipBehavior: Clip.antiAlias,
      child: body,
    );
  }
}

/// An icon on a tinted rounded square.
class YfBadge extends StatelessWidget {
  const YfBadge(this.icon, {super.key, this.size = YfSize.badge, this.filled = false, this.color});

  final IconData icon;
  final double size;

  /// The app's colour instead of its tint: this thing is on.
  final bool filled;
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Container(
      width: size,
      height: size,
      decoration: BoxDecoration(
        color: color ?? (filled ? p.accent : p.accentSoft),
        borderRadius: BorderRadius.circular(size * 0.35),
      ),
      child: Icon(icon, size: size * 0.5, color: filled ? p.onAccent : p.accentText),
    );
  }
}

/// Icon, title, one line of detail, and something on the right. With [onTap]
/// and no [trailing] it ends in a chevron.
class YfRow extends StatelessWidget {
  const YfRow({
    super.key,
    required this.icon,
    required this.title,
    this.detail,
    this.trailing,
    this.onTap,
  });

  final IconData icon;
  final String title;
  final String? detail;
  final Widget? trailing;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final row = ConstrainedBox(
      constraints: const BoxConstraints(minHeight: 48),
      child: Row(
        spacing: YfSpace.m,
        children: [
          YfBadge(icon),
          Expanded(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 2,
              children: [
                Text(title, style: YfType.strong.copyWith(color: p.ink)),
                if (detail != null) Text(detail!, style: YfType.caption.copyWith(color: p.inkSoft)),
              ],
            ),
          ),
          ?trailing,
          if (onTap != null && trailing == null) Icon(Ph.caretRight, size: 16, color: p.inkFaint),
        ],
      ),
    );
    if (onTap == null) return MergeSemantics(child: row);
    return YfPress(onTap: onTap, radius: YfRadii.badge, child: row);
  }
}

/// A [YfRow] that turns something on or off. The whole row is the switch.
class YfSwitchRow extends StatelessWidget {
  const YfSwitchRow({
    super.key,
    required this.icon,
    required this.title,
    required this.value,
    required this.onChanged,
    this.detail,
  });

  final IconData icon;
  final String title;
  final String? detail;
  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Semantics(
      toggled: value,
      enabled: onChanged != null,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onChanged == null ? null : () => onChanged!(!value),
        child: YfRow(
          icon: icon,
          title: title,
          detail: detail,
          trailing: ExcludeSemantics(
            child: YfSwitch(value: value, onChanged: onChanged),
          ),
        ),
      ),
    ),
  );
}

/// The switch on its own. Prefer [YfSwitchRow], which names it.
class YfSwitch extends StatelessWidget {
  const YfSwitch({super.key, required this.value, required this.onChanged});

  final bool value;
  final ValueChanged<bool>? onChanged;

  @override
  Widget build(BuildContext context) => SizedBox(
    width: 48,
    height: YfSize.minTap,
    child: FittedBox(
      child: Switch(
        value: value,
        onChanged: onChanged,
        materialTapTargetSize: MaterialTapTargetSize.shrinkWrap,
      ),
    ),
  );
}

/// A named slider with its value on the right.
class YfSliderRow extends StatelessWidget {
  const YfSliderRow({
    super.key,
    required this.label,
    required this.value,
    required this.onChanged,
    this.onChangeEnd,
    this.icon,
    this.min = 0,
    this.max = 100,
    this.unit = '%',
    this.labelWidth = 92,
  });

  final String label;
  final double value;
  final ValueChanged<double>? onChanged;
  final ValueChanged<double>? onChangeEnd;
  final IconData? icon;
  final double min;
  final double max;

  /// Written straight after the number: `%`, ` ms`, ` fps`.
  final String unit;
  final double labelWidth;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final style = YfType.strong.copyWith(fontSize: 14, color: p.ink);
    String say(double v) => '${v.round()}$unit';
    return SizedBox(
      height: YfSize.minTap,
      child: Row(
        children: [
          if (icon != null) ...[
            Icon(icon, size: 20, color: p.inkSoft),
            const SizedBox(width: YfSpace.m),
          ],
          SizedBox(
            width: labelWidth,
            child: ExcludeSemantics(
              child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: style),
            ),
          ),
          Expanded(
            child: Semantics(
              label: label,
              child: Slider(
                value: value.clamp(min, max),
                min: min,
                max: max,
                semanticFormatterCallback: say,
                onChanged: onChanged,
                onChangeEnd: onChangeEnd,
              ),
            ),
          ),
          SizedBox(
            width: 58,
            child: ExcludeSemantics(
              child: Text(
                say(value),
                maxLines: 1,
                textAlign: TextAlign.right,
                style: YfType.numberSmall.copyWith(fontSize: 14, color: p.inkSoft),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

/// A heading between cards, with an optional quiet note on the right.
class YfSection extends StatelessWidget {
  const YfSection(this.title, {super.key, this.note, this.trailing});

  final String title;
  final String? note;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Padding(
      padding: const EdgeInsets.only(top: YfSpace.s),
      child: Row(
        spacing: YfSpace.m,
        children: [
          Expanded(
            child: Semantics(
              header: true,
              child: Text(title, style: YfType.title.copyWith(color: p.ink)),
            ),
          ),
          if (note != null) Text(note!, style: YfType.caption.copyWith(color: p.inkSoft)),
          ?trailing,
        ],
      ),
    );
  }
}

/// An empty screen: one icon, one line, one thing to do.
class YfEmpty extends StatelessWidget {
  const YfEmpty({
    super.key,
    required this.icon,
    required this.title,
    required this.detail,
    this.action,
  });

  final IconData icon;
  final String title;
  final String detail;
  final Widget? action;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Center(
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 340),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            YfBadge(icon, size: 64),
            const SizedBox(height: YfSpace.xl),
            Text(
              title,
              textAlign: TextAlign.center,
              style: YfType.heading.copyWith(color: p.ink),
            ),
            const SizedBox(height: YfSpace.s),
            Text(
              detail,
              textAlign: TextAlign.center,
              style: YfType.body.copyWith(color: p.inkSoft),
            ),
            if (action != null) ...[const SizedBox(height: YfSpace.xl), action!],
          ],
        ),
      ),
    );
  }
}

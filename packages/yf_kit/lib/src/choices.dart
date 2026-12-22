import 'package:material_ui/material_ui.dart';

import 'palette.dart';
import 'press.dart';
import 'tokens.dart';
import 'type.dart';

/// Two to four choices that swap what's below them.
class YfSegmented<T> extends StatelessWidget {
  const YfSegmented({
    super.key,
    required this.values,
    required this.labels,
    required this.value,
    required this.onChanged,
  }) : assert(values.length == labels.length, 'one label per value');

  final List<T> values;
  final List<String> labels;
  final T value;
  final ValueChanged<T> onChanged;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final n = values.length;
    final index = values.indexOf(value).clamp(0, n - 1);
    return Container(
      height: 52,
      padding: const EdgeInsets.all(4),
      decoration: BoxDecoration(
        color: p.raised,
        borderRadius: BorderRadius.circular(YfRadii.quiet),
      ),
      child: Stack(
        children: [
          AnimatedAlign(
            duration: context.yfCalm ? Duration.zero : YfMotion.standard,
            curve: YfMotion.spring,
            alignment: AlignmentDirectional(n == 1 ? 0 : index / (n - 1) * 2 - 1, 0),
            child: FractionallySizedBox(
              widthFactor: 1 / n,
              heightFactor: 1,
              child: DecoratedBox(
                decoration: BoxDecoration(
                  color: p.isDark ? p.line : p.surface,
                  borderRadius: BorderRadius.circular(12),
                ),
              ),
            ),
          ),
          Row(
            children: [
              for (var i = 0; i < n; i++)
                Expanded(
                  child: YfPress(
                    radius: 12,
                    selected: i == index,
                    onTap: () => onChanged(values[i]),
                    child: SizedBox.expand(
                      child: Center(
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 6),
                          child: FittedBox(
                            fit: BoxFit.scaleDown,
                            child: Text(
                              labels[i],
                              maxLines: 1,
                              style: YfType.strong.copyWith(
                                fontSize: 14,
                                color: i == index ? p.ink : p.inkSoft,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
  }
}

/// One option in [YfChips].
@immutable
class YfChoice<T> {
  const YfChoice(this.value, this.label, {this.icon});
  final T value;
  final String label;
  final IconData? icon;
}

/// Any number of choices. Wraps by default; [scroll] keeps them on one line.
class YfChips<T> extends StatelessWidget {
  const YfChips({
    super.key,
    required this.choices,
    required this.value,
    required this.onChanged,
    this.scroll = false,
    this.inCard = false,
  });

  final List<YfChoice<T>> choices;
  final T? value;
  final ValueChanged<T> onChanged;
  final bool scroll;

  /// Set inside a card, so unselected chips stay visible on it.
  final bool inCard;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final chips = [
      for (final c in choices)
        _Chip(
          choice: c,
          selected: c.value == value,
          color: inCard ? p.raised : p.surface,
          onTap: () => onChanged(c.value),
        ),
    ];
    return scroll
        ? SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            clipBehavior: Clip.none,
            child: Row(spacing: YfSpace.s, children: chips),
          )
        : Wrap(spacing: YfSpace.s, runSpacing: YfSpace.s, children: chips);
  }
}

class _Chip extends StatelessWidget {
  const _Chip({
    required this.choice,
    required this.selected,
    required this.color,
    required this.onTap,
  });

  final YfChoice<Object?> choice;
  final bool selected;
  final Color color;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final fg = selected ? p.onAccent : p.ink;
    return YfPress(
      onTap: onTap,
      radius: YfRadii.chip,
      selected: selected,
      color: selected ? p.accent : color,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: YfSize.chip),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 15),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: 7,
            children: [
              if (choice.icon != null) Icon(choice.icon, size: 18, color: fg),
              Text(choice.label, style: YfType.strong.copyWith(fontSize: 14, color: fg)),
            ],
          ),
        ),
      ),
    );
  }
}

/// A coloured tile a person recognises by colour: presets, deck buttons,
/// sound pads. Icon at the top, name at the bottom.
class YfTile extends StatelessWidget {
  const YfTile({
    super.key,
    required this.label,
    required this.color,
    required this.onColor,
    required this.onTap,
    this.onLongPress,
    this.icon,
    this.detail,
    this.corner,
    this.progress,
    this.height = 112,
    this.selected,
  });

  final String label;
  final Color color;
  final Color onColor;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final IconData? icon;
  final String? detail;

  /// A short live value at the top right: `2:14`, `64%`.
  final String? corner;

  /// 0 to 1 while a sound or timer runs.
  final double? progress;
  final double height;
  final bool? selected;

  @override
  Widget build(BuildContext context) {
    Widget body = Padding(
      padding: const EdgeInsets.all(YfSpace.m),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              if (icon != null) Icon(icon, size: 26, color: onColor),
              const Spacer(),
              if (corner != null) Text(corner!, style: YfType.numberSmall.copyWith(color: onColor)),
            ],
          ),
          Expanded(
            child: LayoutBuilder(
              builder: (context, box) {
                final big = height >= 100 && box.maxWidth >= 72;
                final style = big ? YfType.title : YfType.strong;
                final line = MediaQuery.textScalerOf(context).scale(style.fontSize!) * 1.15;
                return Align(
                  alignment: AlignmentDirectional.bottomStart,
                  child: Text(
                    label,
                    maxLines: detail != null || box.maxHeight < line * 2 ? 1 : 2,
                    overflow: TextOverflow.ellipsis,
                    style: style.copyWith(color: onColor, height: 1.15),
                  ),
                );
              },
            ),
          ),
          if (detail != null)
            Text(
              detail!,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: YfType.caption.copyWith(color: onColor),
            ),
        ],
      ),
    );
    if (progress != null) {
      body = Stack(
        fit: StackFit.expand,
        children: [
          FractionallySizedBox(
            alignment: AlignmentDirectional.centerStart,
            widthFactor: progress!.clamp(0, 1),
            child: ColoredBox(color: onColor.withValues(alpha: 0.16)),
          ),
          body,
        ],
      );
    }
    return YfPress(
      onTap: onTap,
      onLongPress: onLongPress,
      radius: YfRadii.card,
      color: color,
      selected: selected,
      haptic: true,
      // The tile keeps its height, so its text may only grow a little.
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.1,
        child: SizedBox(height: height, child: body),
      ),
    );
  }
}

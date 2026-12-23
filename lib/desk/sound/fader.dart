import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// One upright volume of the mixer. It moves with the mouse, the wheel and the arrow keys.
class Fader extends StatefulWidget {
  const Fader({
    super.key,
    required this.icon,
    required this.label,
    required this.value,
    required this.onChanged,
  });

  final IconData icon;
  final String label;

  /// From 0 to 1.
  final double value;
  final ValueChanged<double> onChanged;

  @override
  State<Fader> createState() => _FaderState();
}

class _FaderState extends State<Fader> {
  static const _height = 170.0;
  double? _moving;
  bool _focused = false;

  double get _now => (_moving ?? widget.value).clamp(0, 1).toDouble();

  void _to(double v) {
    final x = v.clamp(0, 1).toDouble();
    setState(() => _moving = x);
    widget.onChanged(x);
  }

  void _step(double by) {
    _to(_now + by);
    setState(() => _moving = null);
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final percent = '${(_now * 100).round()}%';
    return YfCard(
      padding: const EdgeInsets.symmetric(horizontal: YfSpace.s, vertical: YfSpace.l),
      child: Column(
        spacing: YfSpace.m,
        children: [
          Icon(widget.icon, size: 22, color: p.accentText),
          Semantics(
            slider: true,
            label: widget.label,
            value: percent,
            increasedValue: '${((_now + 0.05).clamp(0, 1) * 100).round()}%',
            decreasedValue: '${((_now - 0.05).clamp(0, 1) * 100).round()}%',
            onIncrease: () => _step(0.05),
            onDecrease: () => _step(-0.05),
            child: FocusableActionDetector(
              mouseCursor: SystemMouseCursors.click,
              onShowFocusHighlight: (v) => setState(() => _focused = v),
              shortcuts: const {
                SingleActivator(LogicalKeyboardKey.arrowUp): _StepIntent(0.05),
                SingleActivator(LogicalKeyboardKey.arrowDown): _StepIntent(-0.05),
              },
              actions: {_StepIntent: CallbackAction<_StepIntent>(onInvoke: (i) => _step(i.by))},
              child: GestureDetector(
                onTapDown: (d) => _to(1 - d.localPosition.dy / _height),
                onTapUp: (_) => setState(() => _moving = null),
                onVerticalDragUpdate: (d) => _to(_now - d.delta.dy / _height),
                onVerticalDragEnd: (_) => setState(() => _moving = null),
                child: Container(
                  width: 46,
                  height: _height,
                  clipBehavior: Clip.antiAlias,
                  decoration: BoxDecoration(
                    color: p.raised,
                    borderRadius: BorderRadius.circular(YfRadii.badge),
                    border: _focused ? Border.all(color: p.accentText, width: 2) : null,
                  ),
                  alignment: Alignment.bottomCenter,
                  child: FractionallySizedBox(
                    heightFactor: _now,
                    widthFactor: 1,
                    child: ColoredBox(color: p.accent),
                  ),
                ),
              ),
            ),
          ),
          Text(percent, style: YfType.number.copyWith(color: p.ink)),
          Text(
            widget.label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: YfType.small.copyWith(color: p.inkSoft),
          ),
        ],
      ),
    );
  }
}

class _StepIntent extends Intent {
  const _StepIntent(this.by);

  final double by;
}

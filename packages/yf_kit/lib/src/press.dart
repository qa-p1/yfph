import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'palette.dart';
import 'tokens.dart';

/// Anything tappable: a quick press-in, a focus ring, a ripple, and the right
/// role for screen readers. Build every custom button on this.
class YfPress extends StatefulWidget {
  const YfPress({
    super.key,
    required this.child,
    this.onTap,
    this.onLongPress,
    this.radius = YfRadii.primary,
    this.label,
    this.selected,
    this.color,
    this.haptic = false,
  });

  final Widget child;
  final VoidCallback? onTap;
  final VoidCallback? onLongPress;
  final double radius;

  /// What a screen reader says. Needed when [child] has no text.
  final String? label;
  final bool? selected;
  final Color? color;
  final bool haptic;

  @override
  State<YfPress> createState() => _YfPressState();
}

class _YfPressState extends State<YfPress> {
  bool _down = false;
  bool _focus = false;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final enabled = widget.onTap != null || widget.onLongPress != null;
    final radius = BorderRadius.circular(widget.radius);
    return Semantics(
      button: true,
      enabled: enabled,
      selected: widget.selected,
      label: widget.label,
      child: AnimatedScale(
        scale: _down && !context.yfCalm ? 0.97 : 1,
        duration: YfMotion.press,
        curve: Curves.easeOut,
        child: AnimatedContainer(
          duration: YfMotion.press,
          foregroundDecoration: BoxDecoration(
            borderRadius: radius,
            border: Border.all(color: _focus ? p.accentText : Colors.transparent, width: 2),
          ),
          child: Material(
            color: widget.color ?? Colors.transparent,
            borderRadius: radius,
            clipBehavior: Clip.antiAlias,
            child: InkWell(
              onTap: widget.onTap == null
                  ? null
                  : () {
                      if (widget.haptic) HapticFeedback.selectionClick();
                      widget.onTap!();
                    },
              onLongPress: widget.onLongPress,
              onSecondaryTap: widget.onLongPress,
              onHighlightChanged: (v) => setState(() => _down = v),
              onFocusChange: (v) => setState(
                () => _focus =
                    FocusManager.instance.highlightMode == FocusHighlightMode.traditional && v,
              ),
              splashColor: p.accent.withValues(alpha: 0.10),
              highlightColor: p.ink.withValues(alpha: 0.03),
              hoverColor: p.ink.withValues(alpha: 0.04),
              focusColor: Colors.transparent,
              child: widget.child,
            ),
          ),
        ),
      ),
    );
  }
}

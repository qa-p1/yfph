import 'package:material_ui/material_ui.dart';

import 'palette.dart';
import 'tokens.dart';
import 'type.dart';

/// The app's name in lowercase with a dot in the app's colour. The dot can
/// carry a state: it breathes while [live] is true.
class YfWordmark extends StatefulWidget {
  const YfWordmark(this.name, {super.key, this.size = 26, this.live = false});

  final String name;
  final double size;
  final bool live;

  @override
  State<YfWordmark> createState() => _YfWordmarkState();
}

class _YfWordmarkState extends State<YfWordmark> with SingleTickerProviderStateMixin {
  late final _c = AnimationController(vsync: this, duration: YfMotion.wave ~/ 2);

  void _sync() {
    final moving = widget.live && !context.yfCalm;
    if (moving && !_c.isAnimating) _c.repeat(reverse: true);
    if (!moving) {
      _c.stop();
      _c.value = 0;
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _sync();
  }

  @override
  void didUpdateWidget(YfWordmark old) {
    super.didUpdateWidget(old);
    _sync();
  }

  @override
  void dispose() {
    _c.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final dot = widget.size * 0.28;
    return Semantics(
      label: widget.name,
      excludeSemantics: true,
      child: Row(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.baseline,
        textBaseline: TextBaseline.alphabetic,
        children: [
          Text(
            widget.name,
            textScaler: TextScaler.noScaling,
            style: YfType.make(
              widget.size,
              780,
              width: 76,
              height: 1.2,
              tracking: -0.027 * widget.size,
            ).copyWith(color: p.ink),
          ),
          SizedBox(width: widget.size * 0.08),
          // Sits on the baseline, like a full stop.
          ScaleTransition(
            scale: Tween(begin: 1.0, end: 1.35).animate(_c),
            child: Text.rich(
              WidgetSpan(
                alignment: PlaceholderAlignment.baseline,
                baseline: TextBaseline.alphabetic,
                child: Baseline(
                  baseline: dot,
                  baselineType: TextBaseline.alphabetic,
                  child: Container(
                    width: dot,
                    height: dot,
                    decoration: BoxDecoration(color: p.accent, shape: BoxShape.circle),
                  ),
                ),
              ),
              style: const TextStyle(fontSize: 1, height: 1),
              textScaler: TextScaler.noScaling,
            ),
          ),
        ],
      ),
    );
  }
}

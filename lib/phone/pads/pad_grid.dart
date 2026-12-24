import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/pads/touch_force.dart';
import 'package:yfph/ui/roles.dart' show swatchByName;

/// Plays a pad or key, or lets it go when the force is 0.
typedef Play = void Function(int which, double force);

/// Sixteen pads for many fingers at once.
class PadGrid extends StatelessWidget {
  const PadGrid({super.key, required this.pads, required this.beat, required this.onPlay});

  final List<Map<String, Object?>> pads;

  /// Whether the beat of the last pad runs.
  final bool beat;
  final Play onPlay;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      const gap = 10.0;
      final side = (box.maxWidth - gap * 3) / 4;
      // On a wide window the pads stay in reach of one hand.
      final size = side.clamp(48.0, 132.0);
      final force = TouchForce();
      final p = context.yf;
      ({Color color, Color on}) tone(String name) => name == 'accent'
          ? (color: p.accent, on: p.onAccent)
          : (color: swatchByName(name).color, on: swatchByName(name).on);
      return Center(
        child: SizedBox(
          width: size * 4 + gap * 3,
          child: Wrap(
            spacing: gap,
            runSpacing: gap,
            children: [
              for (final (i, pad) in pads.indexed)
                SizedBox.square(
                  dimension: size,
                  child: _Pad(
                    name: pad.str('name'),
                    color: tone(pad.str('tone')).color,
                    on: tone(pad.str('tone')).on,
                    lit: beat && i == 15,
                    force: force,
                    onPlay: (v) => onPlay(i, v),
                  ),
                ),
            ],
          ),
        ),
      );
    },
  );
}

/// Takes every finger at once, so that the page does not scroll below playing hands.
class PlayArea extends StatelessWidget {
  const PlayArea({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => RawGestureDetector(
    gestures: {
      EagerGestureRecognizer: GestureRecognizerFactoryWithHandlers<EagerGestureRecognizer>(
        EagerGestureRecognizer.new,
        (_) {},
      ),
    },
    child: child,
  );
}

class _Pad extends StatefulWidget {
  const _Pad({
    required this.name,
    required this.color,
    required this.on,
    required this.lit,
    required this.force,
    required this.onPlay,
  });

  final String name;
  final Color color, on;
  final bool lit;
  final TouchForce force;
  final ValueChanged<double> onPlay;

  @override
  State<_Pad> createState() => _PadState();
}

class _PadState extends State<_Pad> {
  final _fingers = <int>{};

  void _down(PointerDownEvent e) {
    setState(() => _fingers.add(e.pointer));
    widget.onPlay(widget.force.of(e));
  }

  void _up(PointerEvent e) {
    if (!_fingers.remove(e.pointer)) return;
    setState(() {});
    if (_fingers.isEmpty) widget.onPlay(0);
  }

  @override
  void dispose() {
    if (_fingers.isNotEmpty) widget.onPlay(0);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final held = _fingers.isNotEmpty;
    return Semantics(
      button: true,
      label: widget.name,
      toggled: widget.name == 'Loop' ? widget.lit : null,
      onTap: () {
        widget.onPlay(0.85);
        widget.onPlay(0);
      },
      excludeSemantics: true,
      child: PlayArea(
        child: Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: _down,
          onPointerUp: _up,
          onPointerCancel: _up,
          child: AnimatedScale(
            scale: held ? 0.94 : 1,
            duration: Duration(milliseconds: held ? 30 : 160),
            child: DecoratedBox(
              decoration: BoxDecoration(
                color: held ? Color.lerp(widget.color, p.ink, .35) : widget.color,
                borderRadius: BorderRadius.circular(YfRadii.card),
                border: widget.lit
                    ? Border.all(color: p.ink, width: 3, strokeAlign: BorderSide.strokeAlignOutside)
                    : null,
              ),
              child: Center(
                child: Padding(
                  padding: const EdgeInsets.all(6),
                  child: FittedBox(
                    child: Text(widget.name, style: YfType.strong.copyWith(color: widget.on)),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

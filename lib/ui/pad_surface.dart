import 'dart:math' as math;

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/pad/input.dart';
import 'package:yfph/core/pad/layout.dart';

/// A controller on the screen: every part of [layout] where it says, each with its own fingers.
class PadSurface extends StatelessWidget {
  const PadSurface({
    super.key,
    required this.layout,
    required this.input,
    required this.onChanged,
    this.chips,
    this.steer = 0,
    this.steerText = '',
    this.onSteerTap,
    this.stickScale = 1,
    this.tick = true,
  });

  final PadLayout layout;
  final PadInput input;

  /// Something was pressed, moved or let go.
  final VoidCallback onChanged;

  /// Shown at the layout's `chips` part.
  final Widget? chips;

  /// How far the wheel is turned, in degrees, and what stands next to it.
  final double steer;
  final String steerText;
  final VoidCallback? onSteerTap;
  final double stickScale;

  /// A small tap in the hand when a button goes down.
  final bool tick;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final rects = layout.resolveRects(box.biggest);
      return Stack(
        children: [
          for (final (i, part) in layout.parts.indexed)
            Positioned.fromRect(
              rect: part.kind == 'stick'
                  ? Rect.fromCenter(
                      center: rects[i].center,
                      width: rects[i].shortestSide * stickScale,
                      height: rects[i].shortestSide * stickScale,
                    )
                  : rects[i],
              child: PadPartView(key: ValueKey('pad-$i-${part.kind}'), part: part, surface: this),
            ),
        ],
      );
    },
  );
}

/// One part. Without a [surface] it is only a picture, for the editor.
class PadPartView extends StatefulWidget {
  const PadPartView({super.key, required this.part, this.surface});

  final PadPart part;
  final PadSurface? surface;

  @override
  State<PadPartView> createState() => _PadPartViewState();
}

class _PadPartViewState extends State<PadPartView> {
  /// Finger by finger, what it holds here.
  final Map<int, Set<String>> _fingers = {};
  int? _finger;
  Offset _knob = Offset.zero;
  double _level = 0;
  DateTime? _lastDown;
  int _gear = 1;

  PadPart get part => widget.part;
  PadSurface? get surface => widget.surface;
  String get _do => '${part.args['do'] ?? ''}';
  String get _label => '${part.args['label'] ?? ''}';

  @override
  void dispose() {
    final s = surface;
    if (s != null) _free(s);
    super.dispose();
  }

  void _free(PadSurface s) {
    for (final f in _fingers.keys) {
      s.input.press((this, f), const {});
    }
    _fingers.clear();
  }

  void _hold(int finger, Set<String> what) {
    final s = surface;
    if (s == null) return;
    final before = _fingers[finger] ?? const {};
    if (before.length == what.length && before.containsAll(what)) return;
    setState(() {
      if (what.isEmpty) {
        _fingers.remove(finger);
      } else {
        _fingers[finger] = what;
      }
    });
    s.input.press((this, finger), what);
    if (s.tick && what.difference(before).isNotEmpty) HapticFeedback.lightImpact();
    s.onChanged();
  }

  bool _lit(String name) => _fingers.values.any((s) => s.contains(name));

  /// Fingers that press names, which may change while the finger slides.
  Widget _press({required Set<String> Function(Offset at) at, required Widget child}) => Listener(
    behavior: HitTestBehavior.opaque,
    onPointerDown: (e) => _hold(e.pointer, at(e.localPosition)),
    onPointerMove: (e) {
      if (_fingers.containsKey(e.pointer)) {
        final now = at(e.localPosition);
        if (now.isNotEmpty) _hold(e.pointer, now);
      }
    },
    onPointerUp: (e) => _hold(e.pointer, const {}),
    onPointerCancel: (e) => _hold(e.pointer, const {}),
    child: child,
  );

  /// One finger that drags something. [moved] gets null when it lets go.
  Widget _drag({required ValueChanged<Offset?> moved, required Widget child}) => Listener(
    behavior: HitTestBehavior.opaque,
    onPointerDown: (e) {
      if (_finger != null || surface == null) return;
      _finger = e.pointer;
      moved(e.localPosition);
    },
    onPointerMove: (e) {
      if (e.pointer == _finger) moved(e.localPosition);
    },
    onPointerUp: (e) => _dropped(e.pointer, moved),
    onPointerCancel: (e) => _dropped(e.pointer, moved),
    child: child,
  );

  void _dropped(int finger, ValueChanged<Offset?> moved) {
    if (finger != _finger) return;
    _finger = null;
    moved(null);
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final size = box.biggest;
      final p = context.yf;
      return MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.2,
        child: switch (part.kind) {
          'stick' => _stick(p, size.shortestSide),
          'dpad' => _cross(p, size, const [
            'dpadUp',
            'dpadRight',
            'dpadDown',
            'dpadLeft',
          ], both: true),
          'face' => _cross(p, size, const ['y', 'b', 'a', 'x'], both: false),
          'pedal' => _pedal(p, size, stays: false),
          'throttle' => _pedal(p, size, stays: true),
          'slide' => _slide(p, size),
          'wheel' => _wheel(p, size),
          'gears' => _gears(p),
          'chips' => surface?.chips ?? _box(p, 'Tilt, vibration, mic', lit: false),
          _ => _button(p),
        },
      );
    },
  );

  Widget _box(
    YfPalette p,
    String label, {
    required bool lit,
    IconData? icon,
    bool raised = false,
  }) => DecoratedBox(
    decoration: BoxDecoration(
      color: lit ? p.accent : (raised ? p.raised : p.surface),
      borderRadius: BorderRadius.circular(YfRadii.quiet),
    ),
    child: Center(
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: YfSpace.xs),
        child: FittedBox(
          fit: BoxFit.scaleDown,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.s,
            children: [
              if (icon != null) Icon(icon, size: 18, color: lit ? p.onAccent : p.ink),
              Text(label, style: YfType.strong.copyWith(color: lit ? p.onAccent : p.ink)),
            ],
          ),
        ),
      ),
    ),
  );

  Widget _button(YfPalette p) {
    final icon = padIcons['${part.args['icon'] ?? ''}'];
    return Semantics(
      button: true,
      label: _label,
      excludeSemantics: true,
      child: _press(
        at: (_) => {_do},
        child: _box(p, _label, lit: _lit(_do), icon: icon, raised: icon != null && _do.length > 2),
      ),
    );
  }

  Widget _stick(YfPalette p, double size) {
    final r = size / 2;
    final knob = size * 0.5;
    final reach = r - knob * 0.42;
    return Semantics(
      label: switch (_do) {
        'right' => 'Right stick',
        'eight' => 'Stick',
        _ => 'Left stick',
      },
      child: _drag(
        moved: (at) {
          final s = surface!;
          if (at == null) {
            _knob = Offset.zero;
            _hold(-1, const {});
          } else {
            final raw = (at - Offset(r, r)) / reach;
            _knob = raw.distance > 1 ? raw / raw.distance : raw;
          }
          setState(() {});
          s.input.stick(_do, _knob);
          s.onChanged();
        },
        child: Listener(
          // Two quick taps press the stick in, and hold it as long as the second one lasts.
          onPointerDown: (_) {
            final now = DateTime.now();
            final quick = _lastDown != null && now.difference(_lastDown!).inMilliseconds < 280;
            _lastDown = now;
            if (quick && _do != 'eight') _hold(-1, {_do == 'right' ? 'rThumb' : 'lThumb'});
          },
          child: Container(
            decoration: BoxDecoration(
              color: p.surface,
              shape: BoxShape.circle,
              border: _fingers.isEmpty ? null : Border.all(color: p.accent, width: 3),
            ),
            child: Align(
              alignment: Alignment(_knob.dx * 0.72, _knob.dy * 0.72),
              child: Container(
                width: knob,
                height: knob,
                decoration: BoxDecoration(color: p.accent, shape: BoxShape.circle),
              ),
            ),
          ),
        ),
      ),
    );
  }

  /// Four round buttons around a middle: the cross, or Y B A X.
  Widget _cross(YfPalette p, Size size, List<String> names, {required bool both}) {
    final side = size.shortestSide;
    final dot = side * (both ? 0.34 : 0.33);
    final centre = Offset(size.width / 2, size.height / 2);
    final arm = Offset((size.width - dot) / 2, (size.height - dot) / 2);
    const ways = [Offset(0, -1), Offset(1, 0), Offset(0, 1), Offset(-1, 0)];
    const icons = [Ph.caretUp, Ph.caretRight, Ph.caretDown, Ph.caretLeft];
    const says = ['D-pad up', 'D-pad right', 'D-pad down', 'D-pad left'];
    (Color, Color) paint(int i) => both
        ? (p.surface, p.ink)
        : switch (names[i]) {
            'y' => (YfSwatch.sun.color, YfSwatch.sun.on),
            'b' => (YfSwatch.brick.color, YfSwatch.brick.on),
            'a' => (YfSwatch.pine.color, YfSwatch.pine.on),
            _ => (p.accent, p.onAccent),
          };
    return _press(
      at: (at) => crossAt(
        Offset((at.dx - centre.dx) / (size.width / 2), (at.dy - centre.dy) / (size.height / 2)),
        both: both,
        clockwiseFromTop: names,
      ),
      child: Stack(
        children: [
          for (var i = 0; i < 4; i++)
            Positioned.fromRect(
              rect: Rect.fromCenter(
                center: centre + Offset(ways[i].dx * arm.dx, ways[i].dy * arm.dy),
                width: dot,
                height: dot,
              ),
              child: Semantics(
                button: true,
                label: both ? says[i] : 'Button ${names[i].toUpperCase()}',
                excludeSemantics: true,
                child: AnimatedScale(
                  scale: _lit(names[i]) ? 0.9 : 1,
                  duration: YfMotion.press,
                  child: DecoratedBox(
                    decoration: BoxDecoration(
                      color: both && _lit(names[i]) ? p.accent : paint(i).$1,
                      shape: BoxShape.circle,
                      border: !both && _lit(names[i]) ? Border.all(color: p.ink, width: 3) : null,
                    ),
                    child: Center(
                      child: both
                          ? Icon(icons[i], size: 20, color: _lit(names[i]) ? p.onAccent : p.ink)
                          : Text(
                              names[i].toUpperCase(),
                              style: YfType.title.copyWith(color: paint(i).$2),
                            ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }

  Widget _pedal(YfPalette p, Size size, {required bool stays}) {
    final fill = switch (_do) {
      'lt' => YfSwatch.brick.color,
      'rt' => YfSwatch.cobalt.color,
      _ => p.raised,
    };
    void set(double v) {
      setState(() => _level = v.clamp(0.0, 1.0));
      surface!.input.level(_do, _level);
      surface!.onChanged();
    }

    return Semantics(
      slider: true,
      label: _label,
      value: '${(_level * 100).round()}%',
      excludeSemantics: true,
      child: _drag(
        // The last bit at the top is full already: a thumb does not reach the very edge.
        moved: (at) =>
            at == null ? (stays ? null : set(0)) : set((size.height - at.dy) / (size.height * 0.9)),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(YfRadii.card),
          child: ColoredBox(
            color: p.surface,
            child: Stack(
              alignment: Alignment.bottomCenter,
              children: [
                FractionallySizedBox(
                  heightFactor: _level,
                  widthFactor: 1,
                  alignment: Alignment.bottomCenter,
                  child: ColoredBox(color: fill),
                ),
                Padding(
                  padding: const EdgeInsets.fromLTRB(YfSpace.xs, 0, YfSpace.xs, YfSpace.l),
                  child: FittedBox(
                    child: Text(
                      _label,
                      style: YfType.strong.copyWith(
                        color: _level > 0.2 && _do != 'lb' ? YfSwatch.cobalt.on : p.ink,
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }

  Widget _slide(YfPalette p, Size size) => Semantics(
    slider: true,
    label: _label,
    child: _drag(
      moved: (at) {
        final v = at == null ? 0.0 : ((at.dx / size.width) * 2 - 1).clamp(-1.0, 1.0);
        setState(() => _knob = Offset(v, 0));
        surface!.input.slide(v);
        surface!.onChanged();
      },
      child: DecoratedBox(
        decoration: BoxDecoration(
          color: p.surface,
          borderRadius: BorderRadius.circular(YfRadii.quiet),
        ),
        child: Stack(
          children: [
            Center(
              child: Text(_label, style: YfType.caption.copyWith(color: p.inkSoft)),
            ),
            Align(
              alignment: Alignment(_knob.dx, 0),
              child: Container(
                width: size.height,
                margin: const EdgeInsets.all(YfSpace.xs),
                decoration: BoxDecoration(
                  color: p.accent,
                  borderRadius: BorderRadius.circular(YfRadii.badge),
                ),
              ),
            ),
          ],
        ),
      ),
    ),
  );

  Widget _wheel(YfPalette p, Size size) => Semantics(
    button: true,
    label: 'Steering wheel. Tap to make this straight ahead',
    child: GestureDetector(
      onTap: surface?.onSteerTap,
      child: Center(
        child: SizedBox.square(
          dimension: size.shortestSide,
          child: CustomPaint(
            painter: _WheelPainter(
              turn: (surface?.steer ?? 0) * math.pi / 180,
              rim: p.ink,
              accent: p.accent,
              hub: p.raised,
            ),
          ),
        ),
      ),
    ),
  );

  Widget _gears(YfPalette p) {
    void shift(int by) {
      final s = surface;
      if (s == null) return;
      final next = (_gear + by).clamp(1, 8);
      setState(() => _gear = next);
      final name = by > 0 ? 'b' : 'x';
      s.input.press((this, name), {name});
      if (s.tick) HapticFeedback.mediumImpact();
      s.onChanged();
      Future<void>.delayed(const Duration(milliseconds: 90), () {
        s.input.press((this, name), const {});
        s.onChanged();
      });
    }

    return FittedBox(
      child: Row(
        mainAxisSize: MainAxisSize.min,
        spacing: YfSpace.xl,
        children: [
          YfIconButton(
            icon: Ph.minus,
            label: 'Shift down',
            color: p.raised,
            size: 50,
            onTap: () => shift(-1),
          ),
          SizedBox(
            width: 30,
            child: Text(
              '$_gear',
              textAlign: TextAlign.center,
              style: YfType.display.copyWith(color: p.ink),
            ),
          ),
          YfIconButton(
            icon: Ph.plus,
            label: 'Shift up',
            color: p.raised,
            size: 50,
            onTap: () => shift(1),
          ),
        ],
      ),
    );
  }
}

/// The pictures a layout may name.
const padIcons = <String, IconData>{
  'copy': Ph.copy,
  'list': Ph.list,
  'hand': Ph.hand,
  'videoCamera': Ph.videoCamera,
  'megaphone': Ph.megaphone,
};

class _WheelPainter extends CustomPainter {
  _WheelPainter({required this.turn, required this.rim, required this.accent, required this.hub});

  final double turn;
  final Color rim;
  final Color accent;
  final Color hub;

  @override
  void paint(Canvas canvas, Size size) {
    final w = size.width;
    final band = w * 0.11;
    final r = (w - band) / 2;
    canvas
      ..translate(w / 2, w / 2)
      ..rotate(turn);
    final spokes = Paint()..color = hub;
    canvas
      ..drawRect(Rect.fromLTRB(-r + band / 2, -w * 0.045, r - band / 2, w * 0.045), spokes)
      ..drawPath(
        Path()
          ..moveTo(-w * 0.17, -w * 0.02)
          ..quadraticBezierTo(0, -w * 0.18, w * 0.17, -w * 0.02)
          ..lineTo(w * 0.07, r - band / 2)
          ..lineTo(-w * 0.07, r - band / 2)
          ..close(),
        spokes,
      )
      ..drawCircle(
        Offset.zero,
        r,
        Paint()
          ..color = rim
          ..style = PaintingStyle.stroke
          ..strokeWidth = band,
      )
      ..drawArc(
        Rect.fromCircle(center: Offset.zero, radius: r),
        -math.pi / 2 - 0.12,
        0.24,
        false,
        Paint()
          ..color = accent
          ..style = PaintingStyle.stroke
          ..strokeWidth = band,
      )
      ..drawCircle(Offset.zero, w * 0.1, Paint()..color = accent);
  }

  @override
  bool shouldRepaint(_WheelPainter old) => old.turn != turn || old.rim != rim;
}

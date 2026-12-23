import 'dart:async';

import 'package:flutter/services.dart' show HapticFeedback;
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// The big round pad: four directions and OK in the middle. A held arrow goes on and on.
class TvArrows extends StatefulWidget {
  const TvArrows({super.key, required this.onKey, this.size = 250});

  final ValueChanged<String> onKey;
  final double size;

  @override
  State<TvArrows> createState() => _TvArrowsState();
}

class _TvArrowsState extends State<TvArrows> {
  String? _down;
  Timer? _again;

  static const _arrows = {
    'up': ('Up', Ph.caretUp, Alignment(0, -.72)),
    'left': ('Left', Ph.caretLeft, Alignment(-.72, 0)),
    'right': ('Right', Ph.caretRight, Alignment(.72, 0)),
    'down': ('Down', Ph.caretDown, Alignment(0, .72)),
  };

  double get _middle => widget.size * .42;

  /// Null outside of the round pad.
  String? _at(Offset p) {
    final d = p - Offset(widget.size / 2, widget.size / 2);
    if (d.distance > widget.size / 2) return null;
    if (d.distance < _middle / 2) return 'ok';
    if (d.dx.abs() > d.dy.abs()) return d.dx > 0 ? 'right' : 'left';
    return d.dy > 0 ? 'down' : 'up';
  }

  void _press(String k) {
    unawaited(HapticFeedback.lightImpact());
    widget.onKey(k);
  }

  void _start(Offset p) {
    final k = _at(p);
    if (k == null) return;
    setState(() => _down = k);
    _press(k);
    if (k == 'ok') return;
    _again = Timer(const Duration(milliseconds: 450), () {
      _again = Timer.periodic(const Duration(milliseconds: 160), (_) => widget.onKey(k));
    });
  }

  void _stop() {
    _again?.cancel();
    if (_down != null) setState(() => _down = null);
  }

  @override
  void dispose() {
    _again?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return SizedBox.square(
      dimension: widget.size,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        excludeFromSemantics: true,
        // The page does not scroll away under a finger that slips on the pad.
        onPanDown: (d) => _start(d.localPosition),
        onPanEnd: (_) => _stop(),
        onPanCancel: _stop,
        child: DecoratedBox(
          decoration: BoxDecoration(color: p.surface, shape: BoxShape.circle),
          child: Stack(
            children: [
              for (final MapEntry(key: k, value: (label, icon, place)) in _arrows.entries)
                Align(
                  alignment: place,
                  child: Semantics(
                    button: true,
                    label: label,
                    onTap: () => _press(k),
                    child: SizedBox.square(
                      dimension: YfSize.minTap,
                      child: Icon(icon, size: 26, color: _down == k ? p.accentText : p.ink),
                    ),
                  ),
                ),
              Center(
                child: Semantics(
                  button: true,
                  label: 'OK',
                  onTap: () => _press('ok'),
                  excludeSemantics: true,
                  child: AnimatedScale(
                    scale: _down == 'ok' ? .95 : 1,
                    duration: const Duration(milliseconds: 90),
                    child: Container(
                      width: _middle,
                      height: _middle,
                      alignment: Alignment.center,
                      decoration: BoxDecoration(color: p.accent, shape: BoxShape.circle),
                      child: Text('OK', style: YfType.title.copyWith(color: p.onAccent)),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

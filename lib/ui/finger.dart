import 'package:flutter/gestures.dart';
import 'package:material_ui/material_ui.dart';

/// Follows one finger from the first touch. The page around it does not scroll meanwhile, which a
/// GestureDetector would let happen.
class Finger extends StatefulWidget {
  const Finger({super.key, this.onStart, required this.onMove, this.onEnd, required this.child});

  final ValueChanged<Offset>? onStart;
  final ValueChanged<PointerMoveEvent> onMove;
  final VoidCallback? onEnd;
  final Widget child;

  @override
  State<Finger> createState() => _FingerState();
}

class _FingerState extends State<Finger> {
  int? _pointer;

  void _up(PointerEvent e) {
    if (e.pointer != _pointer) return;
    _pointer = null;
    widget.onEnd?.call();
  }

  @override
  Widget build(BuildContext context) => RawGestureDetector(
    gestures: {
      EagerGestureRecognizer: GestureRecognizerFactoryWithHandlers<EagerGestureRecognizer>(
        EagerGestureRecognizer.new,
        (_) {},
      ),
    },
    child: Listener(
      behavior: HitTestBehavior.opaque,
      onPointerDown: (e) {
        if (_pointer != null) return;
        _pointer = e.pointer;
        widget.onStart?.call(e.localPosition);
      },
      onPointerMove: (e) {
        if (e.pointer == _pointer) widget.onMove(e);
      },
      onPointerUp: _up,
      onPointerCancel: _up,
      child: widget.child,
    ),
  );
}

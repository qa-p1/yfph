import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:screen_brightness/screen_brightness.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import 'package:yf_kit/yf_kit.dart';

/// Keeps the screen awake, and makes it nearly black when nobody touches it for a while.
class DimWhenIdle extends StatefulWidget {
  const DimWhenIdle({
    super.key,
    required this.on,
    required this.say,
    required this.child,
    this.after = const Duration(seconds: 45),
  });

  final bool on;

  /// What the dark screen says.
  final String say;
  final Duration after;
  final Widget child;

  @override
  State<DimWhenIdle> createState() => _DimWhenIdleState();
}

class _DimWhenIdleState extends State<DimWhenIdle> {
  Timer? _timer;
  bool _dim = false;

  @override
  void initState() {
    super.initState();
    if (widget.on) _begin();
  }

  @override
  void didUpdateWidget(DimWhenIdle old) {
    super.didUpdateWidget(old);
    if (widget.on == old.on) return;
    widget.on ? _begin() : _end();
  }

  void _begin() {
    WakelockPlus.enable().ignore();
    _wake();
  }

  void _end() {
    _timer?.cancel();
    WakelockPlus.disable().ignore();
    if (_dim) {
      _dim = false;
      ScreenBrightness.instance.resetApplicationScreenBrightness().ignore();
    }
  }

  void _wake() {
    _timer?.cancel();
    if (!widget.on) return;
    if (_dim) {
      setState(() => _dim = false);
      ScreenBrightness.instance.resetApplicationScreenBrightness().ignore();
    }
    _timer = Timer(widget.after, () {
      setState(() => _dim = true);
      ScreenBrightness.instance.setApplicationScreenBrightness(0.01).ignore();
    });
  }

  @override
  void dispose() {
    _end();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = YfBrand.yfph.dark;
    return Listener(
      onPointerDown: (_) => _wake(),
      child: Stack(
        fit: StackFit.expand,
        children: [
          widget.child,
          if (_dim)
            ColoredBox(
              color: p.bg,
              child: Center(
                child: Padding(
                  padding: const EdgeInsets.all(YfSpace.xl),
                  child: Text(
                    '${widget.say} Tap to wake the screen.',
                    textAlign: TextAlign.center,
                    style: YfType.strong.copyWith(color: p.inkFaint),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

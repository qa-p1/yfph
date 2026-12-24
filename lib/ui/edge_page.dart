import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:screen_brightness/screen_brightness.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import 'package:yf_kit/yf_kit.dart';

/// Something that fills the whole glass and stays awake: a piece of the wall, a photo, a clock, a
/// lamp. A tap shows what else can be done, and it goes away again.
class EdgePage extends StatefulWidget {
  const EdgePage({
    super.key,
    required this.child,
    required this.onClose,
    this.actions = const [],
    this.brightness,
  });

  final Widget child;
  final VoidCallback onClose;

  /// Buttons beside "Close".
  final List<Widget> actions;

  /// 0 to 1 for the light of the screen. Null leaves it.
  final double? brightness;

  @override
  State<EdgePage> createState() => _EdgePageState();
}

class _EdgePageState extends State<EdgePage> {
  Timer? _hide;
  bool _menu = false;

  @override
  void initState() {
    super.initState();
    unawaited(SystemChrome.setEnabledSystemUIMode(SystemUiMode.immersiveSticky));
    WakelockPlus.enable().ignore();
    if (widget.brightness != null) _light();
  }

  @override
  void didUpdateWidget(EdgePage old) {
    super.didUpdateWidget(old);
    if (old.brightness != widget.brightness) _light();
  }

  void _light() {
    final b = widget.brightness;
    final s = ScreenBrightness.instance;
    (b == null
            ? s.resetApplicationScreenBrightness()
            : s.setApplicationScreenBrightness(b.clamp(0, 1).toDouble()))
        .ignore();
  }

  @override
  void dispose() {
    _hide?.cancel();
    unawaited(SystemChrome.setEnabledSystemUIMode(SystemUiMode.edgeToEdge));
    WakelockPlus.disable().ignore();
    if (widget.brightness != null) {
      ScreenBrightness.instance.resetApplicationScreenBrightness().ignore();
    }
    super.dispose();
  }

  void _tap() {
    _hide?.cancel();
    setState(() => _menu = !_menu);
    if (!_menu) return;
    _hide = Timer(const Duration(seconds: 5), () {
      if (mounted) setState(() => _menu = false);
    });
  }

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: false,
    onPopInvokedWithResult: (did, _) {
      if (!did) widget.onClose();
    },
    child: Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Scaffold(
        backgroundColor: YfSwatch.night.color,
        resizeToAvoidBottomInset: false,
        body: Stack(
          fit: StackFit.expand,
          children: [
            Semantics(
              button: true,
              label: 'Show the buttons',
              onTap: _tap,
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                excludeFromSemantics: true,
                onTap: _tap,
                child: widget.child,
              ),
            ),
            if (_menu)
              SafeArea(
                minimum: const EdgeInsets.all(YfSpace.xl),
                child: Align(
                  alignment: Alignment.bottomCenter,
                  child: Wrap(
                    alignment: WrapAlignment.center,
                    spacing: YfSpace.s,
                    runSpacing: YfSpace.s,
                    children: [
                      ...widget.actions,
                      YfQuietButton(
                        label: 'Close',
                        icon: Ph.x,
                        expand: false,
                        onTap: widget.onClose,
                      ),
                    ],
                  ),
                ),
              ),
          ],
        ),
      ),
    ),
  );
}

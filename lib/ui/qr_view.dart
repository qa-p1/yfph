import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mobile_scanner/mobile_scanner.dart';
import 'package:permission_handler/permission_handler.dart';
import 'package:yf_kit/yf_kit.dart';

/// Reads codes, or in tests and on computers a stand-in that shows nothing.
typedef QrViewBuilder = Widget Function({
  required ValueChanged<String> onCode,
  VoidCallback? onRefused,
  bool torch,
});

final qrViewProvider = Provider<QrViewBuilder>((ref) => _build);

Widget _build({required ValueChanged<String> onCode, VoidCallback? onRefused, bool torch = false}) {
  final phone =
      defaultTargetPlatform == TargetPlatform.android ||
      defaultTargetPlatform == TargetPlatform.iOS;
  if (!phone) return const _NoCamera('This device has no camera to scan with.');
  return QrView(onCode: onCode, onRefused: onRefused, torch: torch);
}

class QrView extends StatefulWidget {
  const QrView({super.key, required this.onCode, this.onRefused, this.torch = false});

  /// Called once for a code, and again only for another one or after two seconds.
  final ValueChanged<String> onCode;
  final VoidCallback? onRefused;

  /// Lights the scene.
  final bool torch;

  @override
  State<QrView> createState() => _QrViewState();
}

class _QrViewState extends State<QrView> with WidgetsBindingObserver {
  final _camera = MobileScannerController(autoStart: false, formats: const [BarcodeFormat.all]);
  StreamSubscription<BarcodeCapture>? _codes;
  bool _refused = false;
  String? _last;
  DateTime _at = DateTime(0);

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _codes = _camera.barcodes.listen((c) {
      final v = c.barcodes.map((b) => b.rawValue).nonNulls.firstOrNull;
      final now = DateTime.now();
      if (v == null || (v == _last && now.difference(_at).inSeconds < 2)) return;
      _last = v;
      _at = now;
      widget.onCode(v);
    }, onError: (Object _) {});
    unawaited(_open());
  }

  Future<void> _open() async {
    final got = await Permission.camera.request();
    if (!mounted) return;
    if (!got.isGranted) {
      setState(() => _refused = true);
      widget.onRefused?.call();
      return;
    }
    setState(() => _refused = false);
    await _camera.start();
    await _light();
  }

  Future<void> _light() async {
    final now = _camera.value.torchState;
    if (now == TorchState.unavailable || !mounted) return;
    if ((now == TorchState.on) != widget.torch) await _camera.toggleTorch();
  }

  @override
  void didUpdateWidget(QrView old) {
    super.didUpdateWidget(old);
    if (old.torch != widget.torch) unawaited(_light());
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (_refused) {
      // Back from the settings, where it may have been allowed.
      if (state == AppLifecycleState.resumed) {
        unawaited(Permission.camera.isGranted.then((ok) => ok && mounted ? _open() : null));
      }
      return;
    }
    if (state == AppLifecycleState.resumed) unawaited(_camera.start());
    if (state == AppLifecycleState.paused) unawaited(_camera.stop());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    unawaited(_codes?.cancel());
    unawaited(_camera.dispose());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => _refused
      ? _NoCamera('yfph may not use the camera.', onFix: openAppSettings)
      : MobileScanner(
          controller: _camera,
          errorBuilder: (_, _) => const _NoCamera('The camera is busy. Close other camera apps.'),
        );
}

class _NoCamera extends StatelessWidget {
  const _NoCamera(this.why, {this.onFix});

  final String why;
  final VoidCallback? onFix;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return ColoredBox(
      color: p.surface,
      child: Center(
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.l),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.m,
            children: [
              Text(
                why,
                textAlign: TextAlign.center,
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
              if (onFix != null)
                YfQuietButton(label: 'Open settings', expand: false, onPage: true, onTap: onFix),
            ],
          ),
        ),
      ),
    );
  }
}

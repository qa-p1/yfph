import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/preview.dart';

/// Displays the live preview stream for [deviceId], dropping frames if rendering is slow
/// and smoothly falling back to a calm still state when nothing arrives for 2 seconds (M7).
class CameraView extends ConsumerStatefulWidget {
  const CameraView({
    super.key,
    required this.deviceId,
    this.fit = BoxFit.cover,
    this.staleTimeout = const Duration(seconds: 2),
    this.label = 'Live camera preview',
    this.waiting,
    this.onSize,
  });

  final String deviceId;
  final BoxFit fit;
  final Duration staleTimeout;

  /// What a screen reader says of the picture.
  final String label;

  /// Shown until the first picture is there.
  final Widget? waiting;

  /// The picture has this many points now.
  final ValueChanged<Size>? onSize;

  @override
  ConsumerState<CameraView> createState() => _CameraViewState();
}

class _CameraViewState extends ConsumerState<CameraView> {
  StreamSubscription<PreviewFrame>? _sub;
  late PreviewDecoder _decoder;
  late PreviewStaleWatch _staleWatch;
  ui.Image? _image;
  bool _stale = true;

  @override
  void initState() {
    super.initState();
    _decoder = PreviewDecoder(
      onImage: (img) {
        if (!mounted) {
          img.dispose();
          return;
        }
        final prev = _image;
        if (prev?.width != img.width || prev?.height != img.height) {
          widget.onSize?.call(Size(img.width.toDouble(), img.height.toDouble()));
        }
        setState(() {
          _image = img;
          _stale = false;
        });
        prev?.dispose();
      },
    );
    _staleWatch = PreviewStaleWatch(
      timeout: widget.staleTimeout,
      onStaleChange: (stale) {
        if (!mounted) return;
        setState(() => _stale = stale);
      },
    );
    _subscribe();
  }

  @override
  void didUpdateWidget(covariant CameraView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.deviceId != widget.deviceId) {
      _sub?.cancel();
      _subscribe();
    }
  }

  void _subscribe() {
    _staleWatch.startWaiting();
    final core = ref.read(coreProvider);
    _sub = core.preview(widget.deviceId).listen((frame) {
      _staleWatch.markFrameArrived();
      _decoder.push(frame);
    });
  }

  @override
  void dispose() {
    _sub?.cancel();
    _staleWatch.dispose();
    _decoder.dispose();
    _image?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final c = context.yf;
    if (_image != null && !_stale) {
      return Semantics(
        label: widget.label,
        child: RawImage(
          image: _image,
          fit: widget.fit,
          width: double.infinity,
          height: double.infinity,
        ),
      );
    }
    if (widget.waiting case final w?) return w;
    return Semantics(
      label: 'Camera preview waiting',
      child: ColoredBox(
        color: c.surface,
        child: Center(
          child: Column(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.s,
            children: [
              Icon(Ph.videoCamera, size: 32, color: c.inkFaint),
              Text('Waiting for picture', style: YfType.small.copyWith(color: c.inkSoft)),
            ],
          ),
        ),
      ),
    );
  }
}

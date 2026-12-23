import 'dart:async';
import 'dart:ui' as ui;

import 'package:yfph/core/models.dart';

/// Decodes RGBA [PreviewFrame]s into [ui.Image]s with drop-while-busy backpressure
/// so a slow window skips frames and never falls behind (M7).
class PreviewDecoder {
  PreviewDecoder({required this.onImage});

  final void Function(ui.Image image) onImage;

  bool _decoding = false;
  bool _disposed = false;
  PreviewFrame? _latestPending;
  int droppedFrames = 0;

  void push(PreviewFrame frame) {
    if (_disposed) return;
    if (_decoding) {
      if (_latestPending != null) droppedFrames++;
      _latestPending = frame;
      return;
    }
    _decode(frame);
  }

  void _decode(PreviewFrame frame) {
    if (_disposed) return;
    if (frame.width <= 0 ||
        frame.height <= 0 ||
        frame.rgba.length < frame.width * frame.height * 4) {
      return;
    }
    _decoding = true;
    ui.decodeImageFromPixels(frame.rgba, frame.width, frame.height, ui.PixelFormat.rgba8888, (
      ui.Image image,
    ) {
      _decoding = false;
      if (_disposed) {
        image.dispose();
        return;
      }
      onImage(image);
      final next = _latestPending;
      _latestPending = null;
      if (next != null) {
        _decode(next);
      }
    });
  }

  void dispose() {
    _disposed = true;
    _latestPending = null;
  }
}

/// Monitors preview stream freshness and emits `true` when nothing arrives for [timeout] (default 2 s).
class PreviewStaleWatch {
  PreviewStaleWatch({this.timeout = const Duration(seconds: 2), required this.onStaleChange});

  final Duration timeout;
  final void Function(bool stale) onStaleChange;
  Timer? _timer;
  bool _stale = true;

  bool get isStale => _stale;

  void markFrameArrived() {
    _timer?.cancel();
    if (_stale) {
      _stale = false;
      onStaleChange(false);
    }
    _timer = Timer(timeout, () {
      _stale = true;
      onStaleChange(true);
    });
  }

  void startWaiting() {
    _timer?.cancel();
    _timer = Timer(timeout, () {
      if (!_stale) {
        _stale = true;
        onStaleChange(true);
      }
    });
  }

  void dispose() {
    _timer?.cancel();
  }
}

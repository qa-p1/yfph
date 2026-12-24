import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/ui/sample_desk.dart';

/// A small grey picture, row by row.
typedef Grey = ({Uint8List px, int w, int h});

/// Takes single photos: a page, a wall of screens. Not the webcam, but it shares its camera.
abstract class Snapper {
  /// What the camera sees.
  Widget view({BoxFit fit = BoxFit.cover});

  /// The size of the picture that [view] shows, upright.
  ValueListenable<Size> get size;

  /// Whether it can light the scene.
  ValueListenable<bool> get hasTorch;

  Future<void> open({bool front = false});
  Future<void> torch(bool on);

  /// A photo as JPEG or PNG.
  Future<Uint8List> shoot();

  /// What it sees right now, upright, small and grey. Null while it is not open.
  Future<Grey?> grey();
  Future<void> close();
}

final snapperProvider = Provider.autoDispose<Snapper>((ref) {
  final media = ref.watch(phoneMediaProvider);
  final s = media == null ? SampleSnapper() : CameraSnapper(media);
  ref.onDispose(() => unawaited(s.close()));
  return s;
});

class CameraSnapper implements Snapper {
  CameraSnapper(this._media);

  final PhoneMedia _media;
  final _view = ValueNotifier<RTCVideoRenderer?>(null);
  final _size = ValueNotifier(Size.zero);
  final _hasTorch = ValueNotifier(false);
  MediaStream? _stream;

  /// The webcam has the camera, and only one can open it.
  bool _shared = false;

  @override
  ValueListenable<Size> get size => _size;
  @override
  ValueListenable<bool> get hasTorch => _hasTorch;

  MediaStreamTrack? get _track => _stream?.getVideoTracks().firstOrNull;

  @override
  Future<void> open({bool front = false}) async {
    await close();
    final webcam = _media.cameraNow;
    final MediaStream stream;
    if (webcam != null) {
      _shared = true;
      stream = webcam;
    } else {
      try {
        stream = await navigator.mediaDevices.getUserMedia(<String, Object?>{
          'audio': false,
          'video': <String, Object?>{
            'facingMode': front ? 'user' : 'environment',
            'width': {'ideal': 3840},
            'height': {'ideal': 2160},
            'frameRate': {'ideal': 30},
          },
        });
      } catch (_) {
        throw const AppFailure(
          FailureCode.noPermission,
          'The camera did not open. Allow the camera for yfph in the settings of your phone.',
        );
      }
    }
    _stream = stream;
    final r = RTCVideoRenderer();
    await r.initialize();
    void sized() {
      if (r.videoWidth == 0) return;
      final s = Size(r.videoWidth.toDouble(), r.videoHeight.toDouble());
      _size.value = r.value.rotation % 180 == 0 ? s : s.flipped;
    }

    r
      ..onResize = sized
      ..onFirstFrameRendered = sized
      ..srcObject = stream;
    _view.value = r;
    _hasTorch.value = await _track?.hasTorch().catchError((Object _) => false) ?? false;
  }

  @override
  Widget view({BoxFit fit = BoxFit.cover}) => ValueListenableBuilder(
    valueListenable: _view,
    builder: (_, r, _) => r == null
        ? const SizedBox.expand()
        : RTCVideoView(
            r,
            objectFit: fit == BoxFit.cover
                ? RTCVideoViewObjectFit.RTCVideoViewObjectFitCover
                : RTCVideoViewObjectFit.RTCVideoViewObjectFitContain,
          ),
  );

  @override
  Future<void> torch(bool on) async => _track?.setTorch(on);

  @override
  Future<Uint8List> shoot() async {
    final track = _track;
    if (track == null) {
      throw const AppFailure(FailureCode.refused, 'The camera is not open yet. Try again.');
    }
    try {
      return (await track.captureFrame()).asUint8List();
    } catch (_) {
      throw const AppFailure(FailureCode.refused, 'The photo did not work. Try again.');
    }
  }

  @override
  Future<Grey?> grey() async {
    final track = _track;
    if (track == null) return null;
    try {
      return switch (await CameraUtils.grey(track)) {
        {'px': final Uint8List px, 'w': final int w, 'h': final int h} => (px: px, w: w, h: h),
        _ => null,
      };
    } catch (_) {
      return null;
    }
  }

  @override
  Future<void> close() async {
    final (r, s, shared) = (_view.value, _stream, _shared);
    _view.value = null;
    _stream = null;
    _shared = false;
    if (r != null) {
      // The page lets go of it first.
      await Future<void>.delayed(const Duration(milliseconds: 50));
      r.srcObject = null;
      await r.dispose();
    }
    if (s != null && !shared) {
      for (final t in s.getTracks()) {
        await t.stop();
      }
      await s.dispose();
    }
  }
}

/// What made-up devices see.
class SampleSnapper implements Snapper {
  @override
  final ValueNotifier<Size> size = ValueNotifier(const Size(1200, 1800));
  @override
  final ValueNotifier<bool> hasTorch = ValueNotifier(true);

  /// One white point.
  static final _photo = base64Decode(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+ip1sAAAAASUVORK5CYII=',
  );

  @override
  Widget view({BoxFit fit = BoxFit.cover}) => const SizedBox.expand(child: SampleDesk());
  @override
  Future<void> open({bool front = false}) async {}
  @override
  Future<void> torch(bool on) async {}
  @override
  Future<Uint8List> shoot() async => _photo;
  @override
  Future<Grey?> grey() async => (px: Uint8List(16), w: 4, h: 4);
  @override
  Future<void> close() async {}
}

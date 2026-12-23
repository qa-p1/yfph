import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/media/rtc_session.dart';

/// Capabilities reported by the current camera hardware so the UI only offers supported controls.
class CameraCapabilities {
  const CameraCapabilities({
    this.hasFront = true,
    this.hasBack = true,
    this.hasTorch = false,
    this.minZoom = 1.0,
    this.maxZoom = 1.0,
  });

  final bool hasFront;
  final bool hasBack;
  final bool hasTorch;
  final double minZoom;
  final double maxZoom;
}

/// Phone camera [RoleDriver] capturing video via `flutter_webrtc` and streaming over [RtcSender] (M4).
class CameraSender implements RoleDriver {
  CameraSender(CoreApi core, {RtcSignalDispatch? onSignal})
    : _rtc = RtcSender(core, 'cam', onSignal: onSignal);

  final RtcSender _rtc;
  MediaStream? _localStream;
  MediaStreamTrack? _videoTrack;
  Map<String, Object?> _currentSettings = const {};
  CameraCapabilities _caps = const CameraCapabilities();

  @override
  RoleId get role => RoleId.camera;

  MediaStream? get localStream => _localStream;
  CameraCapabilities get capabilities => _caps;

  @override
  Future<void> start(Map<String, Object?> settings) async {
    _currentSettings = Map<String, Object?>.of(settings);
    final res = (settings['res'] as num?)?.toInt() ?? 1080;
    final fps = (settings['fps'] as num?)?.toInt() ?? 30;
    final lens = (settings['lens'] as String?) ?? 'front';
    final (width, height) = _resolutionFor(res);

    try {
      final stream = await navigator.mediaDevices.getUserMedia(<String, Object?>{
        'audio': false,
        'video': <String, Object?>{
          'facingMode': lens == 'back' ? 'environment' : 'user',
          'width': {'ideal': width},
          'height': {'ideal': height},
          'frameRate': {'ideal': fps},
        },
      });
      final tracks = stream.getVideoTracks();
      if (tracks.isEmpty) {
        await stream.dispose();
        throw AppFailure.fromCode(FailureCode.notFound);
      }
      _localStream = stream;
      _videoTrack = tracks.first;
      _caps = await _probeCapabilities(tracks.first);
      await _applyTrackControls(settings);
      await _rtc.start(
        tracks.first,
        maxBitrate: videoMaxBitrateBps(res: res, fps: fps),
      );
    } on AppFailure {
      rethrow;
    } catch (_) {
      throw AppFailure.fromCode(FailureCode.noPermission);
    }
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    final prevLens = _currentSettings['lens'];
    final nextLens = settings['lens'];
    _currentSettings = {..._currentSettings, ...settings};
    final track = _videoTrack;
    if (track == null) return;

    if (prevLens != null && nextLens != null && prevLens != nextLens) {
      try {
        await Helper.switchCamera(track);
      } catch (_) {}
    }
    await _applyTrackControls(_currentSettings);
  }

  Future<void> _applyTrackControls(Map<String, Object?> s) async {
    final track = _videoTrack;
    if (track == null) return;
    final zoom = (s['zoom'] as num?)?.toDouble();
    if (zoom != null) {
      try {
        await Helper.setZoom(track, zoom.clamp(_caps.minZoom, _caps.maxZoom));
      } catch (_) {}
    }
    final torch = s['torch'] as bool?;
    if (torch != null && _caps.hasTorch) {
      try {
        await track.setTorch(torch);
      } catch (_) {}
    }
  }

  Future<CameraCapabilities> _probeCapabilities(MediaStreamTrack track) async {
    var hasTorch = false;
    try {
      hasTorch = await track.hasTorch();
    } catch (_) {}
    return CameraCapabilities(
      hasFront: true,
      hasBack: true,
      hasTorch: hasTorch,
      minZoom: 1.0,
      maxZoom: 4.0,
    );
  }

  static (int, int) _resolutionFor(int res) => switch (res) {
    >= 2160 => (3840, 2160),
    >= 1080 => (1920, 1080),
    _ => (1280, 720),
  };

  @override
  Future<void> stop() async {
    await _rtc.stop();
    final track = _videoTrack;
    _videoTrack = null;
    if (track != null) {
      try {
        await track.stop();
      } catch (_) {}
    }
    final stream = _localStream;
    _localStream = null;
    if (stream != null) {
      try {
        await stream.dispose();
      } catch (_) {}
    }
  }
}

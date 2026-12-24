import 'dart:async';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/phone_audio.dart';
import 'package:yfph/media/rtc_session.dart';

/// One lens of this phone.
@immutable
class Lens {
  const Lens({required this.id, required this.label, required this.front});

  final String id;

  /// `Front`, `Back`, `Wide` or `Tele`.
  final String label;
  final bool front;
}

/// What the camera in use can do, so that pages show only controls that work.
@immutable
class CameraAbilities {
  const CameraAbilities({
    this.lenses = const [],
    this.torch = false,
    this.minZoom = 1,
    this.maxZoom = 8,
    this.focus = false,
    this.height = 2160,
    this.fps = 60,
  });

  final List<Lens> lenses;
  final bool torch;
  final double minZoom;
  final double maxZoom;

  /// The largest picture and the most pictures a second.
  final int height;
  final int fps;

  /// The focus can be set by hand.
  final bool focus;

  Lens? get wide => lenses.where((l) => l.label == 'Wide').firstOrNull;

  /// The zoom steps to offer: half when a wide lens or the camera itself can do it.
  List<double> get steps => [
    if (minZoom <= 0.6 || wide != null) 0.5,
    for (final z in const [1.0, 2.0, 5.0])
      if (z <= maxZoom) z,
  ];
}

/// Turns the names the system gives its cameras into the ones people use.
List<Lens> nameLenses(List<({String id, String label, String? facing})> cams) {
  final out = <Lens>[];
  var front = 0;
  var back = 0;
  for (final c in cams) {
    final l = c.label.toLowerCase();
    final isFront = c.facing == 'user' || l.contains('front') || l.contains('truedepth');
    if (l.contains('dual') || l.contains('triple') || l.contains('lidar') || l.contains('desk')) {
      // The same lenses again, joined by the system.
      continue;
    }
    if (isFront) {
      front++;
      out.add(Lens(id: c.id, label: front == 1 ? 'Front' : 'Front $front', front: true));
      continue;
    }
    back++;
    final name = l.contains('ultra')
        ? 'Wide'
        : l.contains('tele')
        ? 'Tele'
        : back == 1
        ? 'Back'
        : 'Back $back';
    out.add(Lens(id: c.id, label: name, front: false));
  }
  return out;
}

/// The phone's camera, sent to the computer: as the webcam in the stream `cam`, or as the desk in
/// front of it in the stream `desk`.
///
/// Lens, size, zoom, torch, focus and exposure happen here. Everything about how the picture looks
/// happens on the computer.
class CameraSender implements RoleDriver {
  CameraSender(
    RtcWire wire, {
    this.role = RoleId.camera,
    String stream = 'cam',
    this.lens = 'front',
    this.onTake,
    this.audio,
  }) : _rtc = RtcSender(wire, stream);

  @override
  final RoleId role;

  /// The lens when none was chosen.
  final String lens;

  /// With this, the sound around the phone goes along with the picture.
  final PhoneAudio? audio;
  MediaStream? _sound;

  /// Makes the others let go of the camera: a phone can only use it for one thing at a time.
  final Future<void> Function(RoleId role)? onTake;

  final RtcSender _rtc;
  MediaStream? _stream;
  MediaStreamTrack? _track;
  Map<String, Object?> _now = const {};

  /// The picture of this phone's camera, for its own screen.
  final ValueNotifier<MediaStream?> picture = ValueNotifier(null);

  /// How large that picture is, once it is open.
  Size? get size {
    final s = _track?.getSettings();
    final (w, h) = (s?['width'], s?['height']);
    return w is num && h is num ? Size(w.toDouble(), h.toDouble()) : null;
  }

  final ValueNotifier<CameraAbilities> abilities = ValueNotifier(const CameraAbilities());

  static int _res(Map<String, Object?> s) => (s['res'] as num?)?.toInt() ?? 1080;
  static int _fps(Map<String, Object?> s) => (s['fps'] as num?)?.toInt() ?? 30;

  static (int, int) sizeFor(int res) => switch (res) {
    >= 2160 => (3840, 2160),
    >= 1080 => (1920, 1080),
    _ => (1280, 720),
  };

  Future<void> _openCamera(Map<String, Object?> s) async {
    final lens = s['lens'] as String? ?? this.lens;
    final (w, h) = sizeFor(_res(s));
    final known = abilities.value.lenses.where((l) => l.id == lens).firstOrNull;
    final back = lens == 'back' || (known != null && !known.front);
    final MediaStream stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia(<String, Object?>{
        'audio': false,
        'video': <String, Object?>{
          'facingMode': back ? 'environment' : 'user',
          if (known != null) 'deviceId': known.id,
          'width': {'ideal': w},
          'height': {'ideal': h},
          'frameRate': {'ideal': _fps(s)},
        },
      });
    } catch (e) {
      final text = '$e'.toLowerCase();
      throw AppFailure.fromCode(
        text.contains('permission') || text.contains('notallowed')
            ? FailureCode.noPermission
            : FailureCode.inUse,
      );
    }
    final track = stream.getVideoTracks().firstOrNull;
    if (track == null) {
      await stream.dispose();
      throw AppFailure.fromCode(FailureCode.notFound);
    }
    _stream = stream;
    _track = track;
    picture.value = stream;
    _point = null;
    // Not waited for: the picture goes out while the lens is still being asked what it can do.
    unawaited(_look(track).then((_) => identical(track, _track) ? _apply(track, _now) : null));
  }

  Future<void> _look(MediaStreamTrack track) async {
    var lenses = abilities.value.lenses;
    if (lenses.isEmpty) {
      try {
        lenses = nameLenses([
          for (final d in await Helper.cameras)
            (id: d.deviceId, label: d.label, facing: d.facingModeOrNull),
        ]);
      } catch (_) {}
    }
    // Android opens the camera a moment after it hands out the track.
    var can = const <String, Object?>{};
    for (var i = 0; i < 10 && can.isEmpty && identical(track, _track); i++) {
      try {
        can = await CameraUtils.abilities(track);
      } catch (_) {
        await Future<void>.delayed(const Duration(milliseconds: 200));
      }
    }
    double number(String k, double or) => (can[k] as num?)?.toDouble() ?? or;
    abilities.value = CameraAbilities(
      lenses: lenses,
      torch: can['torch'] == true,
      minZoom: number('minZoom', 1),
      maxZoom: number('maxZoom', 1),
      focus: can['focus'] == true,
      height: number('height', 2160).round(),
      fps: number('fps', 60).round(),
    );
  }

  Future<void> _closeCamera() async {
    picture.value = null;
    final (track, stream) = (_track, _stream);
    _track = null;
    _stream = null;
    try {
      await track?.stop();
      await stream?.dispose();
    } catch (_) {}
  }

  @override
  Future<void> start(Map<String, Object?> settings) async {
    await stop();
    await onTake?.call(role);
    _now = Map.of(settings);
    await _openCamera(_now);
    if (audio case final a?) {
      await a.use(by: this, mic: true);
      try {
        _sound = await navigator.mediaDevices.getUserMedia(const <String, Object?>{
          'video': false,
          // What this phone plays itself must not be heard as a sound of the room.
          'audio': <String, Object?>{
            'echoCancellation': true,
            'noiseSuppression': false,
            'autoGainControl': true,
          },
        });
      } catch (_) {
        await _closeCamera();
        throw const AppFailure(
          FailureCode.noPermission,
          'Allow the microphone for yfph in the settings of your phone.',
        );
      }
    }
    await _rtc.start(
      track: _track,
      stream: _stream,
      sound: _sound,
      maxBitrate: videoMaxBitrateBps(res: _res(_now), fps: _fps(_now)),
    );
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    final old = _now;
    _now = {...old, ...settings};
    if (_track == null) return;
    final reopen =
        _now['lens'] != old['lens'] || _res(_now) != _res(old) || _fps(_now) != _fps(old);
    if (!reopen) {
      await _controls(_now, old);
      return;
    }
    // A phone cannot open two of its cameras at once, so the old one closes first.
    await _closeCamera();
    try {
      await _openCamera(_now);
    } on AppFailure {
      // That lens or size does not work here: back to what did.
      _now = {..._now, 'lens': old['lens'], 'res': old['res'], 'fps': old['fps']};
      await _openCamera(_now);
      YfLog.warn('camera', 'kept the old lens and size');
    }
    await _rtc.replace(
      _track!,
      _stream!,
      maxBitrate: videoMaxBitrateBps(res: _res(_now), fps: _fps(_now)),
    );
  }

  static const _own = ['zoom', 'torch', 'lock', 'focus'];
  (double, double)? _point;

  /// Everything the lens itself does, all at once: the system forgets what is left out.
  Future<void> _controls(Map<String, Object?> s, Map<String, Object?> old) async {
    final track = _track;
    if (track == null || _own.every((k) => s[k] == old[k])) return;
    if (s['lock'] != true) _point = null;
    await _apply(track, s);
  }

  Future<void> _apply(MediaStreamTrack track, Map<String, Object?> s) async {
    final can = abilities.value;
    final point = _point;
    try {
      await CameraUtils.controls(track, {
        'zoom': ((s['zoom'] as num?)?.toDouble() ?? 1).clamp(can.minZoom, can.maxZoom),
        'torch': can.torch && s['torch'] == true,
        'lock': s['lock'] == true,
        if (can.focus && s['focus'] is num) 'focus': (s['focus']! as num).toDouble(),
        if (point != null) ...{'x': point.$1, 'y': point.$2},
      });
    } catch (_) {
      YfLog.info('camera', 'this lens cannot be set by hand');
    }
  }

  /// Sharp and bright at this point of the picture. Both values go from 0 to 1.
  Future<void> focusAt(double x, double y) async {
    final track = _track;
    if (track == null) return;
    _point = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
    await _apply(track, {..._now, 'focus': null, 'lock': false});
  }

  @override
  Future<void> stop() async {
    await _rtc.stop();
    await _closeCamera();
    final sound = _sound;
    _sound = null;
    if (sound == null) return;
    for (final t in sound.getTracks()) {
      await t.stop();
    }
    await sound.dispose();
    await audio?.use(by: this, mic: false);
  }
}

extension on MediaDeviceInfo {
  String? get facingModeOrNull {
    final l = label.toLowerCase();
    if (l.contains('facing front')) return 'user';
    if (l.contains('facing back')) return 'environment';
    return null;
  }
}

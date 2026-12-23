import 'dart:async';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/rtc_session.dart';

/// Which stream of the computer shows a role on this phone.
const screenStreams = {
  RoleId.screen: 'screen',
  RoleId.remote: 'remote',
  RoleId.stream: 'game',
  RoleId.draw: 'draw',
  RoleId.wall: 'wall',
};

/// A screen of the computer on this phone, for one of [screenStreams] or a stream of its own.
class ScreenPlayer implements RoleDriver {
  ScreenPlayer(RtcWire wire, this.role, {String? stream}) {
    _rtc = RtcReceiver(wire, stream ?? screenStreams[role]!, onStream: _onStream);
  }

  @override
  final RoleId role;
  late final RtcReceiver _rtc;
  RTCVideoRenderer? _view;
  MediaStream? _stream;

  /// What to show, once a first picture is there.
  final ValueNotifier<RTCVideoRenderer?> picture = ValueNotifier(null);

  /// The size of that picture.
  final ValueNotifier<Size> size = ValueNotifier(Size.zero);

  @override
  Future<void> start(Map<String, Object?> settings) async {
    if (_view == null) {
      final v = RTCVideoRenderer();
      await v.initialize();
      v
        ..onResize = _onSize
        ..onFirstFrameRendered = _onSize;
      _view = v..srcObject = _stream;
    }
    await _rtc.start();
  }

  void _onStream(MediaStream? s) {
    _stream = s;
    _view?.srcObject = s;
    if (s == null) picture.value = null;
  }

  void _onSize() {
    final v = _view;
    if (v == null || _stream == null || v.videoWidth == 0) return;
    size.value = Size(v.videoWidth.toDouble(), v.videoHeight.toDouble());
    picture.value = v;
  }

  /// Which picture is sent is the computer's part.
  @override
  Future<void> change(Map<String, Object?> settings) async {}

  @override
  Future<void> stop() async {
    await _rtc.stop();
    picture.value = null;
    final v = _view;
    _view = null;
    _stream = null;
    if (v != null) {
      // The page lets go of it first.
      await Future<void>.delayed(const Duration(milliseconds: 50));
      v.srcObject = null;
      await v.dispose();
    }
  }

  /// How many pictures a second arrive.
  Future<int?> fps() => _rtc.videoFps();
}

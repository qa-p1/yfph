import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/services.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/rtc_session.dart';

/// Lets the service that Android wants for this start, once the person allowed it.
typedef AllowCast = Future<void> Function(RoleId role);

const _refused = AppFailure(
  FailureCode.refused,
  'You did not allow it on your phone. Try again and choose the whole screen.',
);

/// The screen of this phone, sent as the stream `phone`. Android asks before each time.
class PhoneScreenSender implements RoleDriver {
  PhoneScreenSender(RtcWire wire, {required this.allow, required this.onEnded})
    : _rtc = RtcSender(wire, 'phone');

  final AllowCast allow;

  /// The person ended it with the button of Android.
  final Future<void> Function(RoleId role) onEnded;
  final RtcSender _rtc;
  MediaStream? _stream;

  @override
  RoleId get role => RoleId.phoneScreen;

  @override
  Future<void> start(Map<String, Object?> settings) async {
    await stop();
    if (!await Helper.requestCapturePermission(fullScreenOnly: true)) throw _refused;
    await allow(role);
    final MediaStream stream;
    try {
      stream = await navigator.mediaDevices.getDisplayMedia(const <String, dynamic>{
        'audio': false,
        'video': {'frameRate': 30},
      });
    } catch (_) {
      throw _refused;
    }
    _stream = stream;
    final track = stream.getVideoTracks().first..onEnded = () => unawaited(onEnded(role));
    await _rtc.start(track: track, stream: stream, maxBitrate: 8_000_000);
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {}

  @override
  Future<void> stop() async {
    await _rtc.stop();
    final s = _stream;
    _stream = null;
    if (s == null) return;
    for (final t in s.getTracks()) {
      t.onEnded = null;
      await t.stop();
    }
    await s.dispose();
  }
}

/// The sound of the apps on this phone, sent as the data stream `phonesound`: a number that counts
/// up, then 10 ms with left and right in turn, 16 bits each, 48 kHz.
class PhoneSoundSender implements RoleDriver {
  PhoneSoundSender(
    RtcWire wire, {
    required this.allow,
    required this.onEnded,
    PhoneSystem? system,
    EventChannel? pcm,
  }) : _rtc = RtcSender(wire, 'phonesound'),
       _system = system ?? PhoneSystem.instance,
       _pcm = pcm ?? const EventChannel('yfph/phone/sound');

  final AllowCast allow;
  final Future<void> Function(RoleId role) onEnded;
  final RtcSender _rtc;
  final PhoneSystem _system;
  final EventChannel _pcm;
  StreamSubscription<Object?>? _sub;
  int _n = 0;

  @override
  RoleId get role => RoleId.phoneSound;

  static Uint8List packet(int n, Uint8List pcm) => Uint8List(4 + pcm.length)
    ..buffer.asByteData().setUint32(0, n & 0xFFFFFFFF, Endian.little)
    ..setRange(4, 4 + pcm.length, pcm);

  @override
  Future<void> start(Map<String, Object?> settings) async {
    await stop();
    final can = await _system.call<Map<Object?, Object?>>('access');
    if (can?['sound'] != true) {
      throw const AppFailure(FailureCode.notSupported, 'This needs Android 10 or newer.');
    }
    if (await _system.call<bool>('cast.ask') != true) throw _refused;
    await allow(role);
    _sub = _pcm.receiveBroadcastStream().listen(
      (e) {
        if (e is Uint8List) _rtc.sendData(packet(++_n, e));
      },
      onDone: () => unawaited(onEnded(role)),
      onError: (Object _) {},
    );
    if (await _system.call<bool>('cast.sound') != true) {
      await stop();
      throw const AppFailure(
        FailureCode.noPermission,
        'Android did not give the sound. Allow the microphone for yfph, which it asks for here too.',
      );
    }
    await _rtc.start(data: true);
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {}

  @override
  Future<void> stop() async {
    await _sub?.cancel();
    _sub = null;
    await _system.call<void>('cast.stop');
    await _rtc.stop();
  }
}

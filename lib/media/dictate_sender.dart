import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/phone_audio.dart';
import 'package:yfph/media/rtc_session.dart';

/// The voice for dictation as the stream `dictate`, or for orders as `order`. Nothing is sent while
/// the sound of the computer is heard instead.
class DictateSender implements RoleDriver {
  DictateSender(
    RtcWire wire, {
    PhoneAudio? audio,
    this.role = RoleId.dictate,
    String stream = 'dictate',
  }) : _rtc = RtcSender(wire, stream),
       _audio = audio ?? PhoneAudio();

  final RtcSender _rtc;
  final PhoneAudio _audio;
  MediaStream? _stream;

  @override
  final RoleId role;

  bool get isOn => _stream != null;

  static bool usesPhone(Map<String, Object?> s) => s['sound'] != 'pc';

  @override
  Future<void> start(Map<String, Object?> settings) async {
    await stop();
    if (!usesPhone(settings)) return;
    await _audio.use(by: this, mic: true);
    final MediaStream stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia(<String, Object?>{
        'video': false,
        // The phone may read a translation aloud, and must not hear itself.
        'audio': <String, Object?>{
          'echoCancellation': true,
          'noiseSuppression': true,
          'autoGainControl': true,
        },
      });
    } catch (e) {
      await _audio.use(by: this, mic: false);
      final text = '$e'.toLowerCase();
      throw AppFailure.fromCode(
        text.contains('permission') || text.contains('notallowed')
            ? FailureCode.noPermission
            : FailureCode.inUse,
      );
    }
    _stream = stream;
    await _rtc.start(track: stream.getAudioTracks().first, stream: stream, maxBitrate: 64_000);
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    if (!settings.containsKey('sound')) return;
    if (usesPhone(settings) != (_stream != null)) await start(settings);
  }

  @override
  Future<void> stop() async {
    await _rtc.stop();
    final s = _stream;
    _stream = null;
    if (s == null) return;
    try {
      for (final t in s.getTracks()) {
        await t.stop();
      }
      await s.dispose();
    } catch (_) {}
    await _audio.use(by: this, mic: false);
  }
}

import 'package:flutter/foundation.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/phone_audio.dart';
import 'package:yfph/media/rtc_session.dart';

/// The phone's microphone, sent to the computer as the stream `mic`.
///
/// - Echo is removed here, because this phone has the speaker. Noise is removed on the computer.
/// - Muted means that no sound leaves the phone.
/// - "Hear myself" plays the voice as others hear it, and only in headphones: over the speaker it
///   would howl.
class MicSender implements RoleDriver {
  MicSender(RtcWire wire, {PhoneAudio? audio, ValueListenable<bool>? headphones})
    : _rtc = RtcSender(wire, 'mic'),
      _wire = wire,
      _audio = audio ?? PhoneAudio(),
      _headphones = headphones ?? ValueNotifier(false);

  final RtcSender _rtc;
  final RtcWire _wire;
  final PhoneAudio _audio;
  final ValueListenable<bool> _headphones;
  late final RtcReceiver _me = RtcReceiver(_wire, 'me', onStream: _hear);
  MediaStream? _mine;
  MediaStream? _stream;
  MediaStreamTrack? _track;
  Map<String, Object?> _now = const {};

  @override
  RoleId get role => RoleId.mic;

  static bool canEnableMonitor({required bool requested, required bool headphonesConnected}) =>
      requested && headphonesConnected;

  static bool _echo(Map<String, Object?> s) => s['echo'] is! bool || s['echo'] == true;

  /// Push to talk sends sound only while the button is held.
  static bool isSilent(Map<String, Object?> s) => s['muted'] == true;

  Future<void> _open(Map<String, Object?> s) async {
    final MediaStream stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia(<String, Object?>{
        'video': false,
        'audio': <String, Object?>{
          'echoCancellation': _echo(s),
          // The computer does both, with better tools.
          'noiseSuppression': false,
          'autoGainControl': false,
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
    final track = stream.getAudioTracks().firstOrNull;
    if (track == null) {
      await stream.dispose();
      throw AppFailure.fromCode(FailureCode.notFound);
    }
    track.enabled = !isSilent(s);
    _stream = stream;
    _track = track;
  }

  Future<void> _close() async {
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
    _now = Map.of(settings);
    await _audio.use(by: this, mic: true);
    await _open(_now);
    _headphones.addListener(_monitor);
    await _me.start();
    await _rtc.start(track: _track, stream: _stream, maxBitrate: 96_000);
  }

  void _hear(MediaStream? s) {
    _mine = s;
    _monitor();
  }

  void _monitor() {
    final on = canEnableMonitor(
      requested: _now['monitor'] == true,
      headphonesConnected: _headphones.value,
    );
    for (final t in _mine?.getAudioTracks() ?? const <MediaStreamTrack>[]) {
      t.enabled = on;
    }
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    final old = _now;
    _now = {...old, ...settings};
    if (_track == null) return;
    if (_echo(old) != _echo(_now)) {
      await _close();
      await _open(_now);
      await _rtc.replace(_track!, _stream!);
    }
    _track!.enabled = !isSilent(_now);
    _monitor();
  }

  @override
  Future<void> stop() async {
    _headphones.removeListener(_monitor);
    await _me.stop();
    await _rtc.stop();
    if (_track != null) await _audio.use(by: this, mic: false);
    await _close();
  }
}

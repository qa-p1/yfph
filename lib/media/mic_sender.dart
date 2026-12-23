import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/media/rtc_session.dart';

/// Phone microphone [RoleDriver] (M6):
/// - Runs acoustic echo cancellation on the phone (which owns the speaker).
/// - Muting disables the audio track on the phone so zero audio leaves the device.
/// - "Hear myself" (`monitor`) is allowed ONLY when headphones are connected, never on speaker.
class MicSender implements RoleDriver {
  MicSender(CoreApi core, {RtcSignalDispatch? onSignal, bool Function()? hasHeadphonesConnected})
    : _rtc = RtcSender(core, 'mic', onSignal: onSignal),
      _hasHeadphonesConnected = hasHeadphonesConnected ?? (() => false);

  final RtcSender _rtc;
  final bool Function() _hasHeadphonesConnected;
  MediaStream? _localStream;
  MediaStreamTrack? _audioTrack;
  bool _muted = false;
  bool _monitorActive = false;

  @override
  RoleId get role => RoleId.mic;

  bool get isMuted => _muted;
  bool get isMonitorActive => _monitorActive;

  /// Pure helper checking whether local sidetone monitoring may play (headphones only!).
  static bool canEnableMonitor({required bool requested, required bool headphonesConnected}) =>
      requested && headphonesConnected;

  @override
  Future<void> start(Map<String, Object?> settings) async {
    final echo = settings['echo'] as bool? ?? true;
    _muted = settings['muted'] as bool? ?? false;
    _monitorActive = canEnableMonitor(
      requested: settings['monitor'] as bool? ?? false,
      headphonesConnected: _hasHeadphonesConnected(),
    );

    try {
      final stream = await navigator.mediaDevices.getUserMedia(<String, Object?>{
        'video': false,
        'audio': <String, Object?>{
          'echoCancellation': echo,
          'noiseSuppression': false, // Engine runs nnnoiseless RNNoise cleanly on the computer.
          'autoGainControl': false, // Engine runs steady-volume AGC on the computer.
          'sampleRate': 48000,
          'channelCount': 1,
        },
      });
      final tracks = stream.getAudioTracks();
      if (tracks.isEmpty) {
        await stream.dispose();
        throw AppFailure.fromCode(FailureCode.notFound);
      }
      _localStream = stream;
      _audioTrack = tracks.first;
      tracks.first.enabled = !_muted;
      await _rtc.start(tracks.first, maxBitrate: 128_000);
    } on AppFailure {
      rethrow;
    } catch (_) {
      throw AppFailure.fromCode(FailureCode.noPermission);
    }
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    if (settings.containsKey('muted')) {
      _muted = settings['muted'] as bool? ?? false;
      if (_audioTrack != null) {
        _audioTrack!.enabled = !_muted;
      }
    }
    if (settings.containsKey('monitor')) {
      _monitorActive = canEnableMonitor(
        requested: settings['monitor'] as bool? ?? false,
        headphonesConnected: _hasHeadphonesConnected(),
      );
    }
  }

  @override
  Future<void> stop() async {
    _monitorActive = false;
    await _rtc.stop();
    final track = _audioTrack;
    _audioTrack = null;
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

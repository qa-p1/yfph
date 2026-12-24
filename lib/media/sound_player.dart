import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/phone_audio.dart';
import 'package:yfph/media/rtc_session.dart';
import 'package:yfph/media/sync_player.dart';

/// The computer's sound on this phone: the stream `pcsound`, which the computer offers, or together with
/// other phones as one of several speakers.
class SoundPlayer implements RoleDriver {
  SoundPlayer(RtcWire wire, {PhoneAudio? audio, this.speaker = const SyncPlayer()})
    : _rtc = RtcReceiver(wire, 'pcsound'),
      _audio = audio ?? PhoneAudio();

  final SyncPlayer speaker;

  /// Which of the two ways is in use, or null.
  bool? _together;

  final RtcReceiver _rtc;
  final PhoneAudio _audio;

  @override
  RoleId get role => RoleId.pcSound;

  /// Mic and speaker at once, without headphones: the computer's sound would go back into the call.
  static bool needsHeadphonesWarning({
    required bool micOn,
    required bool pcSoundOn,
    required bool headphonesConnected,
  }) => micOn && pcSoundOn && !headphonesConnected;

  @override
  Future<void> start(Map<String, Object?> settings) async {
    await _audio.use(sound: true);
    await _use(settings['together'] == true);
  }

  Future<void> _use(bool? together) async {
    if (_together == together) return;
    final was = _together;
    _together = together;
    if (was == true) await speaker.stop();
    if (was == false) await _rtc.stop();
    try {
      if (together == true) await speaker.start();
      if (together == false) await _rtc.start();
    } catch (_) {
      _together = null;
      await _audio.use(sound: false);
      rethrow;
    }
  }

  /// Everything else, like whether the computer's own speakers are silent, is the computer's part.
  @override
  Future<void> change(Map<String, Object?> settings) async {
    if (_together != null) await _use(settings['together'] == true);
  }

  @override
  Future<void> stop() async {
    if (_together == null) return;
    await _use(null);
    await _audio.use(sound: false);
  }
}

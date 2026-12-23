import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';
import 'package:yfph/core/rtc_wire.dart';
import 'package:yfph/media/phone_audio.dart';
import 'package:yfph/media/rtc_session.dart';

/// The computer's sound on this phone: the stream `pcsound`, which the computer offers.
class SoundPlayer implements RoleDriver {
  SoundPlayer(RtcWire wire, {PhoneAudio? audio})
    : _rtc = RtcReceiver(wire, 'pcsound'),
      _audio = audio ?? PhoneAudio();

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
    await _rtc.start();
  }

  /// Whether the computer's own speakers are silent is the computer's part.
  @override
  Future<void> change(Map<String, Object?> settings) async {}

  @override
  Future<void> stop() async {
    if (!_rtc.isOpen) return;
    await _rtc.stop();
    await _audio.use(sound: false);
  }
}

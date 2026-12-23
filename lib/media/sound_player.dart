import 'package:yfph/core/models.dart';
import 'package:yfph/core/role_driver.dart';

/// Plays stereo PC desktop sound on the phone (`pcSound`) and checks acoustic feedback safety (A3).
class SoundPlayer implements RoleDriver {
  SoundPlayer({bool Function()? hasHeadphonesConnected})
    : _hasHeadphonesConnected = hasHeadphonesConnected ?? (() => false);

  final bool Function() _hasHeadphonesConnected;
  bool _playing = false;
  bool _mutePcSpeakers = true;

  @override
  RoleId get role => RoleId.pcSound;

  bool get isPlaying => _playing;
  bool get mutePcSpeakers => _mutePcSpeakers;

  /// Returns `true` when mic AND phone speaker playback are active simultaneously without headphones,
  /// signaling the Sound page to offer switching to headphones to avoid an acoustic feedback loop.
  static bool needsHeadphonesWarning({
    required bool micOn,
    required bool pcSoundOn,
    required bool headphonesConnected,
  }) => micOn && pcSoundOn && !headphonesConnected;

  bool shouldOfferHeadphones({required bool micOn}) => needsHeadphonesWarning(
    micOn: micOn,
    pcSoundOn: _playing,
    headphonesConnected: _hasHeadphonesConnected(),
  );

  @override
  Future<void> start(Map<String, Object?> settings) async {
    _mutePcSpeakers = settings['mute_pc'] as bool? ?? true;
    _playing = true;
  }

  @override
  Future<void> change(Map<String, Object?> settings) async {
    if (settings.containsKey('mute_pc')) {
      _mutePcSpeakers = settings['mute_pc'] as bool? ?? true;
    }
  }

  @override
  Future<void> stop() async {
    _playing = false;
  }
}

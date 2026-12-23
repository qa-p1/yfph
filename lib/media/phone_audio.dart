import 'dart:io';

import 'package:flutter_webrtc/flutter_webrtc.dart';

/// How the phone's sound system is set up. A mic needs the mode for calls, which removes echo.
/// Sound alone gets the mode for music, which is louder and in stereo.
class PhoneAudio {
  final _mics = <Object>{};
  bool _sound = false;

  bool get _mic => _mics.isNotEmpty;

  /// [by] uses the mic, or does no more. Several can at once.
  Future<void> use({Object? by, bool? mic, bool? sound}) async {
    if (mic != null) mic ? _mics.add(by ?? this) : _mics.remove(by ?? this);
    _sound = sound ?? _sound;
    if (!_mic && !_sound) {
      if (Platform.isAndroid) {
        try {
          await Helper.clearAndroidCommunicationDevice();
        } catch (_) {}
      }
      return;
    }
    try {
      if (Platform.isAndroid) {
        await Helper.setAndroidAudioConfiguration(
          _mic ? AndroidAudioConfiguration.communication : AndroidAudioConfiguration.media,
        );
        if (_mic) await Helper.setSpeakerphoneOnButPreferBluetooth();
      } else if (Platform.isIOS) {
        await Helper.setAppleAudioConfiguration(
          AppleAudioConfiguration(
            appleAudioCategory: _mic
                ? AppleAudioCategory.playAndRecord
                : AppleAudioCategory.playback,
            appleAudioCategoryOptions: {
              AppleAudioCategoryOption.mixWithOthers,
              if (_mic) ...{
                AppleAudioCategoryOption.allowBluetooth,
                AppleAudioCategoryOption.defaultToSpeaker,
              },
            },
            appleAudioMode: _mic ? AppleAudioMode.videoChat : AppleAudioMode.default_,
          ),
        );
      }
    } catch (_) {}
  }
}

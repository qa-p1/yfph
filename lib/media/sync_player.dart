import 'dart:io';

import 'package:yfph/core/bridge/api.dart' as frb;
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';

/// This phone as one of several speakers. The sound comes over the link to the Rust part, which plays every
/// piece at the moment that it belongs to, by the clock of the computer.
class SyncPlayer {
  const SyncPlayer();

  Future<void> start() async {
    await frb.speakerTurn(on_: true);
    if (!Platform.isAndroid) return;
    if (await PhoneSystem.instance.call<bool>('speaker.start') != true) {
      await frb.speakerTurn(on_: false);
      throw const AppFailure(
        FailureCode.notSupported,
        'This phone cannot play together with others.',
      );
    }
  }

  Future<void> stop() async {
    if (Platform.isAndroid) await PhoneSystem.instance.call<void>('speaker.stop');
    await frb.speakerTurn(on_: false);
  }
}

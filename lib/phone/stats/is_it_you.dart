import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:local_auth/local_auth.dart';
import 'package:yfph/core/log.dart';

/// Asks for a fingerprint or a face. False when it was not given, or the phone has none set up.
final isItYouProvider = Provider<Future<bool> Function(String why)>(
  (_) => (why) async {
    try {
      return await LocalAuthentication().authenticate(
        localizedReason: why,
        biometricOnly: true,
        sensitiveTransaction: false,
        persistAcrossBackgrounding: true,
      );
    } on Object catch (e) {
      YfLog.warn('unlock', 'not asked: ${e.runtimeType}');
      return false;
    }
  },
);

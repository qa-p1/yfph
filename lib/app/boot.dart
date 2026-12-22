import 'dart:io';

import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';

/// Chooses the right [CoreApi] implementation for this device and environment.
/// `YFPH_FAKE=1` selects [FakeCore]; phone uses `RealCore` (L4); computer uses `EngineCore` (L4).
Future<CoreApi> bootCore({bool? forceFake}) async {
  final fakeEnv = Platform.environment['YFPH_FAKE'] == '1';
  final useFake = forceFake ?? fakeEnv;
  final kind = currentDeviceKind();

  if (useFake) {
    YfLog.info('boot', 'starting FakeCore (${kind.wire})');
    return FakeCore(start: FakeCore.connected(meKind: kind), emitPeriodic: true);
  }

  // RealCore (phone) and EngineCore (computer) replace this fallback in L4.
  YfLog.info('boot', 'starting bootstrap core (${kind.wire})');
  return FakeCore(start: FakeCore.connected(meKind: kind), emitPeriodic: true);
}

DeviceKind currentDeviceKind() {
  if (Platform.isAndroid) return DeviceKind.android;
  if (Platform.isIOS) return DeviceKind.ios;
  if (Platform.isWindows) return DeviceKind.windows;
  if (Platform.isMacOS) return DeviceKind.macos;
  return DeviceKind.linux;
}

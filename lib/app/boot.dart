import 'dart:io';

import 'package:path_provider/path_provider.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/engine_core.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/real_core.dart';
import 'package:yfph/media/phone_media.dart';

PhoneMedia? _phoneMedia;

/// This phone's camera, mic and controller. Null on computers and with made-up devices.
PhoneMedia? get bootedPhoneMedia => _phoneMedia;

/// Chooses the right [CoreApi] implementation for this device and environment (L4).
/// - `YFPH_FAKE=1` -> [FakeCore]
/// - Phone (Android / iOS) -> [RealCore] backed by `rust/bridge`
/// - Computer (Windows / macOS / Linux) -> [EngineCore] backed by `yfph-engine`
Future<CoreApi> bootCore({bool? forceFake}) async {
  final fakeEnv = Platform.environment['YFPH_FAKE'] == '1';
  final useFake = forceFake ?? fakeEnv;
  final kind = currentDeviceKind();

  if (useFake) {
    YfLog.info('boot', 'starting FakeCore (${kind.wire})');
    return FakeCore(start: FakeCore.connected(meKind: kind), emitPeriodic: true);
  }

  final dir = await resolveDataDir();
  if (kind.isComputer) {
    final exe = resolveEnginePath();
    YfLog.info('boot', 'starting EngineCore (${kind.wire})');
    final engine = EngineCore(dataDir: dir, engineExecutable: exe, deviceKind: kind);
    try {
      await engine.start();
    } on AppFailure catch (f) {
      YfLog.warn('boot', 'engine did not start in time: ${f.code.wire}');
      // EngineCore keeps FailureCode.engineDown on state.problem so the UI offers Try again.
    }
    return engine;
  }

  YfLog.info('boot', 'starting RealCore (${kind.wire})');
  final phone = RealCore(
    dataDir: dir.path,
    deviceName: Platform.localHostname,
    deviceKind: kind,
    capabilities: defaultPhoneCapabilities(kind),
  );
  _phoneMedia = PhoneMedia(phone);
  await phone.start();
  _phoneMedia!.start();
  return phone;
}

DeviceKind currentDeviceKind() {
  if (Platform.isAndroid) return DeviceKind.android;
  if (Platform.isIOS) return DeviceKind.ios;
  if (Platform.isWindows) return DeviceKind.windows;
  if (Platform.isMacOS) return DeviceKind.macos;
  return DeviceKind.linux;
}

Set<RoleId> defaultPhoneCapabilities(DeviceKind kind) => {
  RoleId.camera,
  RoleId.mic,
  RoleId.touchpad,
  RoleId.keyboard,
  RoleId.media,
  RoleId.deck,
  RoleId.slides,
  RoleId.gamepad,
  RoleId.pcSound,
  if (kind == DeviceKind.android) ...{RoleId.phoneSound, RoleId.phoneScreen},
  RoleId.party,
  RoleId.screen,
  RoleId.remote,
  RoleId.stream,
  RoleId.draw,
  RoleId.wall,
  RoleId.watch,
  RoleId.scan,
  RoleId.shoot,
  RoleId.avatar,
  RoleId.dictate,
  RoleId.pads,
  RoleId.access,
};

/// Resolves app data directory (`YFPH_DIR` override or platform application support dir).
Future<Directory> resolveDataDir() async {
  final envDir = Platform.environment['YFPH_DIR'];
  if (envDir != null && envDir.trim().isNotEmpty) {
    final dir = Directory(envDir.trim());
    await dir.create(recursive: true);
    return dir;
  }
  try {
    final support = await getApplicationSupportDirectory();
    await support.create(recursive: true);
    return support;
  } catch (_) {
    final fallback = Directory('${Directory.systemTemp.path}/yfph');
    await fallback.create(recursive: true);
    return fallback;
  }
}

/// Resolves the `yfph-engine` binary path (`YFPH_ENGINE` override or bundled beside app).
String resolveEnginePath() {
  final override = Platform.environment['YFPH_ENGINE'];
  if (override != null && override.trim().isNotEmpty) {
    return override.trim();
  }
  final binName = Platform.isWindows ? 'yfph-engine.exe' : 'yfph-engine';
  final exeDir = File(Platform.resolvedExecutable).parent.path;
  final candidates = [
    '$exeDir/$binName',
    '$exeDir/data/$binName',
    if (Platform.isMacOS) '$exeDir/../Resources/$binName',
    'rust/target/release/$binName',
    'rust/target/debug/$binName',
  ];
  for (final c in candidates) {
    if (File(c).existsSync()) return c;
  }
  return binName;
}

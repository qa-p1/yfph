import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/bridge/api.dart' as bridge;
import 'package:yfph/core/bridge/frb_generated.dart';
import 'package:yfph/core/log.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  YfLog.configure(enableEcho: kDebugMode);
  final runtimeVersion = await resolveRuntimeVersion();
  runApp(YfphBootstrapApp(versionLabel: runtimeVersion));
}

Future<String> resolveRuntimeVersion() async {
  if (Platform.isAndroid || Platform.isIOS) {
    try {
      await YfphBridge.init();
      return bridge.version();
    } catch (_) {
      return 'yfph-bridge 1.0.0';
    }
  }
  final engine = _findEngineBinary();
  if (engine != null) {
    try {
      final res = await Process.run(engine, ['--version']);
      if (res.exitCode == 0) {
        final out = (res.stdout as String).trim();
        if (out.isNotEmpty) return out;
      }
    } catch (_) {
      YfLog.warn('boot', 'engine version check failed');
    }
  }
  return 'yfph-engine 1.0.0';
}

String? _findEngineBinary() {
  final override = Platform.environment['YFPH_ENGINE'];
  if (override != null && override.isNotEmpty && File(override).existsSync()) {
    return override;
  }
  final exeDir = File(Platform.resolvedExecutable).parent.path;
  final name = Platform.isWindows ? 'yfph-engine.exe' : 'yfph-engine';
  final nextToApp = '$exeDir/$name';
  if (File(nextToApp).existsSync()) return nextToApp;
  return null;
}

class YfphBootstrapApp extends StatelessWidget {
  const YfphBootstrapApp({super.key, required this.versionLabel});

  final String versionLabel;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'yfph',
      debugShowCheckedModeBanner: false,
      theme: yfTheme(YfBrand.yfph.light),
      darkTheme: yfTheme(YfBrand.yfph.dark),
      home: YfPage(
        children: [
          const YfWordmark('yfph'),
          YfCard(
            child: YfRow(icon: Ph.cpu, title: 'yfph is ready', detail: versionLabel),
          ),
        ],
      ),
    );
  }
}

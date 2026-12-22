import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/app/boot.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/log.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  YfLog.configure(enableEcho: kDebugMode);
  final core = await bootCore();
  runApp(ProviderScope(overrides: [coreProvider.overrideWithValue(core)], child: const YfphApp()));
}

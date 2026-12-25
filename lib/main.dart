import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yfph/app/app.dart';
import 'package:yfph/app/boot.dart';
import 'package:yfph/app/quiet_binding.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/licences.dart';
import 'package:yfph/core/log.dart';
import 'package:yfph/desk/smoke.dart';
import 'package:yfph/desk/tray/desk_window.dart';
import 'package:yfph/media/phone_media.dart';

Future<void> main(List<String> args) async {
  YfphBinding.start();
  YfLog.configure(enableEcho: kDebugMode);
  LicenseRegistry.addLicense(ourLicences);
  final window = currentDeviceKind().isComputer ? DeskWindow(await resolveDataDir()) : null;
  // yfph runs already, and has shown its window.
  if (window != null && !await window.claim()) exit(0);
  final core = await bootCore();
  runApp(
    ProviderScope(
      overrides: [
        coreProvider.overrideWithValue(core),
        deskWindowProvider.overrideWithValue(window),
        phoneMediaProvider.overrideWithValue(bootedPhoneMedia),
      ],
      child: const YfphApp(),
    ),
  );
  // The first picture is there first, so that the window is known.
  await WidgetsBinding.instance.endOfFrame;
  await window?.start(core, hidden: args.contains(DeskWindow.hiddenFlag));
  if (window != null) answerSmoke('main');
}

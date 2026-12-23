import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';

/// What has to be typed to reach yfph from a terminal of this computer.
final terminalWordProvider = Provider<String>((ref) => terminalWord());

/// `yfph` when the terminal knows it. The packages for Windows and Debian see to that. A yfph from a disk image or a
/// folder is called by its place.
String terminalWord({Map<String, String>? env, String? app, bool? windows}) {
  final e = env ?? Platform.environment;
  final win = windows ?? Platform.isWindows;
  final path = e['PATH'] ?? e['Path'] ?? '';
  final name = win ? 'yfph.cmd' : 'yfph';
  for (final dir in path.split(win ? ';' : ':')) {
    if (dir.isNotEmpty && File('$dir/$name').existsSync()) return 'yfph';
  }
  // The place an AppImage runs from is gone after it quits.
  final image = e['APPIMAGE'];
  final here = File(app ?? Platform.resolvedExecutable).parent.path;
  final sign = win ? r'\' : '/';
  final at = image ?? '$here${sign}yfph-engine${win ? '.exe' : ''}';
  if (!at.contains(' ')) return at;
  // PowerShell runs what is in quotes only after an ampersand.
  return win ? '& "$at"' : '"$at"';
}

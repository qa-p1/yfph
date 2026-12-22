import 'dart:convert';
import 'dart:io';

import 'package:yfph/core/log.dart';

/// Atomic JSON persistence. Writes to a temporary file first, then renames.
/// If a file cannot be parsed, it is renamed to `<name>.broken` and `read()` returns null.
class JsonStore {
  JsonStore(this.file, {this.onBroken});

  final File file;
  final void Function(File brokenFile)? onBroken;

  Future<Map<String, Object?>?> read() async {
    if (!await file.exists()) return null;
    try {
      final raw = await file.readAsString();
      final decoded = jsonDecode(raw);
      if (decoded is Map) {
        return {for (final e in decoded.entries) e.key.toString(): e.value};
      }
      await _quarantine();
      return null;
    } catch (_) {
      await _quarantine();
      return null;
    }
  }

  Future<void> write(Map<String, Object?> v, {bool stopBeforeRenameForTest = false}) async {
    await file.parent.create(recursive: true);
    final tmp = File('${file.path}.tmp');
    final encoded = const JsonEncoder.withIndent('  ').convert(v);
    await tmp.writeAsString('$encoded\n', flush: true);
    if (stopBeforeRenameForTest) return;
    if (Platform.isWindows && await file.exists()) {
      await file.delete();
    }
    await tmp.rename(file.path);
  }

  Future<void> _quarantine() async {
    final broken = File('${file.path}.broken');
    try {
      if (await broken.exists()) await broken.delete();
      if (await file.exists()) {
        await file.rename(broken.path);
        YfLog.warn('store', 'moved unreadable file to ${broken.path}');
        onBroken?.call(broken);
      }
    } catch (_) {
      YfLog.warn('store', 'failed to move unreadable file ${file.path}');
    }
  }
}

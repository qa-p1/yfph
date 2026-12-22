import 'dart:io';

/// Central logger for yfph. All app logging goes through here.
/// Never log keys, pairing codes, typed text, or pairing links.
abstract final class YfLog {
  static const int _maxBytes = 1024 * 1024;
  static File? _file;
  static bool echo = false;

  static void configure({Directory? dataDir, bool enableEcho = false}) {
    echo = enableEcho;
    if (dataDir != null) {
      dataDir.createSync(recursive: true);
      _file = File('${dataDir.path}/log.txt');
    }
  }

  static void info(String tag, String message) => _write('INFO', tag, message);
  static void warn(String tag, String message) => _write('WARN', tag, message);
  static void error(String tag, String message) => _write('ERROR', tag, message);
  static void debug(String tag, String message) => _write('DEBUG', tag, message);

  static void _write(String level, String tag, String message) {
    final line = '${DateTime.now().toUtc().toIso8601String()} [$level] $tag: $message';
    if (echo) {
      // ignore: avoid_print
      print(line);
    }
    final f = _file;
    if (f == null) return;
    try {
      if (f.existsSync() && f.lengthSync() >= _maxBytes) {
        final prev = File('${f.path}.prev');
        if (prev.existsSync()) prev.deleteSync();
        f.renameSync(prev.path);
      }
      f.writeAsStringSync('$line\n', mode: FileMode.append, flush: true);
    } catch (_) {
      // Logging must never crash the app.
    }
  }
}

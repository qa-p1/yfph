import 'dart:convert';
import 'dart:io';

/// How much of a running yfph costs: processor and memory of the app and of its engine, and the sizes of what was built.
///
///   dart run tool/measure.dart [--seconds 30] [--idle]
///
/// 100 % is one whole core. With `--idle` it ends with 1 when the engine takes 1 % or more, which is too much while nothing is on.
Future<void> main(List<String> args) async {
  final at = args.indexOf('--seconds');
  final seconds = at >= 0 && at + 1 < args.length ? int.parse(args[at + 1]) : 30;
  final before = await _look();
  if (before.isEmpty) {
    stderr.writeln('yfph is not running.');
    exitCode = 3;
    return;
  }
  final watch = Stopwatch()..start();
  await Future<void>.delayed(Duration(seconds: seconds));
  final after = await _look();
  final time = watch.elapsedMilliseconds / 1000;
  var tooMuch = false;
  for (final MapEntry(key: pid, value: a) in after.entries) {
    final b = before[pid];
    if (b == null) continue;
    final part = (a.busy - b.busy) / time * 100;
    stdout.writeln(
      '${a.name.padRight(14)} ${part.toStringAsFixed(1).padLeft(6)} % of a core, ${a.mb.toStringAsFixed(0)} MB',
    );
    if (a.name.startsWith('yfph-engine') && part >= 1) tooMuch = true;
  }
  for (final dir in [
    'dist',
    'build/linux/x64/release/bundle',
    'build/windows/x64/runner/Release',
  ]) {
    final d = Directory(dir);
    if (!d.existsSync()) continue;
    for (final f in d.listSync().whereType<File>()) {
      final mb = f.lengthSync() / 1e6;
      if (mb >= 1) stdout.writeln('${mb.toStringAsFixed(1).padLeft(6)} MB  ${f.path}');
    }
  }
  if (tooMuch && args.contains('--idle')) {
    stderr.writeln('The engine works although nothing is on.');
    exitCode = 1;
  }
}

typedef _Now = ({String name, double busy, double mb});

/// Every yfph by its number: how many seconds it has worked since it started, and its memory.
Future<Map<int, _Now>> _look() async {
  final out = <int, _Now>{};
  if (Platform.isWindows) {
    final r = await Process.run('powershell', [
      '-NoProfile',
      '-Command',
      r'Get-Process yfph, yfph-engine -ErrorAction SilentlyContinue | '
          r'ForEach-Object { "$($_.Id) $($_.TotalProcessorTime.TotalMilliseconds) $($_.WorkingSet64) $($_.ProcessName)" }',
    ]);
    for (final l in const LineSplitter().convert('${r.stdout}')) {
      final w = l.trim().split(' ');
      if (w.length < 4) continue;
      final busy = double.parse(w[1].replaceAll(',', '.')) / 1000;
      out[int.parse(w[0])] = (name: w[3], busy: busy, mb: int.parse(w[2]) / 1e6);
    }
    return out;
  }
  if (Platform.isLinux) {
    // In hundredths of a second, which `ps` rounds away.
    for (final d in Directory('/proc').listSync().whereType<Directory>()) {
      final pid = int.tryParse(d.path.split('/').last);
      if (pid == null) continue;
      try {
        final name = File('${d.path}/comm').readAsStringSync().trim();
        if (name != 'yfph' && name != 'yfph-engine') continue;
        final stat = File('${d.path}/stat').readAsStringSync();
        final w = stat.substring(stat.lastIndexOf(')') + 2).split(' ');
        final pages = int.parse(w[21]);
        out[pid] = (
          name: name,
          busy: (int.parse(w[11]) + int.parse(w[12])) / 100,
          mb: pages * 4096 / 1e6,
        );
      } on FileSystemException {
        // It ended meanwhile.
      }
    }
    return out;
  }
  final r = await Process.run('ps', ['-axo', 'pid=,time=,rss=,comm=']);
  for (final l in const LineSplitter().convert('${r.stdout}')) {
    final m = RegExp(r'^\s*(\d+)\s+(?:(\d+):)?(\d+):([\d.]+)\s+(\d+)\s+(.+)$').firstMatch(l);
    final name = m?[6]!.split('/').last;
    if (m == null || (name != 'yfph' && name != 'yfph-engine')) continue;
    final busy = int.parse(m[2] ?? '0') * 3600 + int.parse(m[3]!) * 60 + double.parse(m[4]!);
    out[int.parse(m[1]!)] = (name: name!, busy: busy, mb: int.parse(m[5]!) * 1024 / 1e6);
  }
  return out;
}

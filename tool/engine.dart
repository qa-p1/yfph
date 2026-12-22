import 'dart:io';

/// Builds `yfph-engine` with Cargo and copies it next to built desktop app bundles.
///
/// Usage:
///   dart run tool/engine.dart build [--release] [--out <dir>]
Future<void> main(List<String> args) async {
  if (args.isEmpty || args.first != 'build') {
    stderr.writeln('Usage: dart run tool/engine.dart build [--release] [--out <dir>]');
    exitCode = 64;
    return;
  }

  final release = args.contains('--release');
  String? explicitOut;
  for (var i = 1; i < args.length; i++) {
    if (args[i] == '--out' && i + 1 < args.length) {
      explicitOut = args[i + 1];
    }
  }

  final cargoArgs = [
    'build',
    '--manifest-path',
    'rust/Cargo.toml',
    '--bin',
    'yfph-engine',
    if (release) '--release',
  ];

  stdout.writeln('Running: cargo ${cargoArgs.join(' ')}');
  final proc = await Process.start('cargo', cargoArgs, mode: ProcessStartMode.inheritStdio);
  final code = await proc.exitCode;
  if (code != 0) {
    exitCode = code;
    return;
  }

  final profile = release ? 'release' : 'debug';
  final exeName = Platform.isWindows ? 'yfph-engine.exe' : 'yfph-engine';
  final built = File('rust/target/$profile/$exeName');
  if (!built.existsSync()) {
    stderr.writeln('Expected engine binary at ${built.path}, but it was not found.');
    exitCode = 1;
    return;
  }

  final targets = <Directory>[];
  if (explicitOut != null) {
    targets.add(Directory(explicitOut)..createSync(recursive: true));
  } else {
    targets.addAll(_bundleDirectories(release));
  }

  if (targets.isEmpty) {
    stdout.writeln('Built ${built.path} (no Flutter desktop bundle directory found yet).');
    return;
  }

  for (final dir in targets) {
    final dest = File('${dir.path}/$exeName');
    built.copySync(dest.path);
    if (!Platform.isWindows) {
      await Process.run('chmod', ['+x', dest.path]);
    }
    stdout.writeln('Copied engine to ${dest.path}');
  }
}

List<Directory> _bundleDirectories(bool release) {
  final results = <Directory>[];
  if (Platform.isLinux) {
    final mode = release ? 'release' : 'debug';
    for (final arch in ['x64', 'arm64']) {
      final d = Directory('build/linux/$arch/$mode/bundle');
      if (d.existsSync()) results.add(d);
    }
  } else if (Platform.isWindows) {
    final mode = release ? 'Release' : 'Debug';
    for (final arch in ['x64', 'arm64']) {
      final d = Directory('build/windows/$arch/runner/$mode');
      if (d.existsSync()) results.add(d);
    }
  } else if (Platform.isMacOS) {
    final mode = release ? 'Release' : 'Debug';
    final d = Directory('build/macos/Build/Products/$mode/yfph.app/Contents/MacOS');
    if (d.existsSync()) results.add(d);
  }
  return results;
}

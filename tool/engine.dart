import 'dart:io';

/// Builds the programs and drivers that the desktop app needs beside it, and copies them there.
///
///   dart run tool/engine.dart build [--release] [--universal] [--out folder]
///
/// - everywhere: `yfph-engine`. `--universal` makes it for both kinds of Mac.
/// - Linux: `yfph-screen`, which gets pictures from Wayland.
/// - Windows: `yfph_vcam.dll`, the camera, also for old 32-bit apps.
/// - macOS: `yfph.driver`, the microphone.
Future<void> main(List<String> args) async {
  if (args.isEmpty || args.first != 'build') {
    stderr.writeln(
      'Usage: dart run tool/engine.dart build [--release] [--universal] [--out <folder>]',
    );
    exitCode = 64;
    return;
  }
  final release = args.contains('--release');
  final at = args.indexOf('--out');
  final out = at > 0 && at + 1 < args.length ? args[at + 1] : null;

  final made = <FileSystemEntity>[
    await _engine(release, universal: args.contains('--universal') && Platform.isMacOS),
    if (Platform.isLinux) await _screen(release),
    if (Platform.isWindows) ...await _camera(),
    if (Platform.isMacOS) await _microphone(),
  ];
  final to = out == null ? _bundles(release) : [Directory(out)..createSync(recursive: true)];
  if (to.isEmpty) stdout.writeln('Built. There is no app to copy to yet: run flutter build first.');
  for (final dir in to) {
    for (final part in made) {
      final name = part.uri.pathSegments.lastWhere((s) => s.isNotEmpty);
      if (part is Directory) {
        // A driver is a folder, which belongs with the resources of the app.
        final res = Directory('${dir.parent.path}/Resources');
        final into = out == null && res.existsSync() ? res : dir;
        final old = Directory('${into.path}/$name');
        if (old.existsSync()) old.deleteSync(recursive: true);
        await _run('cp', ['-R', part.path, into.path]);
      } else {
        File(part.path).copySync('${dir.path}/$name');
      }
      stdout.writeln('Copied $name to ${dir.path}');
    }
  }
}

Future<void> _run(String program, List<String> args) async {
  stdout.writeln('$program ${args.join(' ')}');
  final p = await Process.start(
    program,
    args,
    mode: ProcessStartMode.inheritStdio,
    runInShell: Platform.isWindows,
  );
  final code = await p.exitCode;
  if (code != 0) {
    stderr.writeln('$program ended with $code');
    exit(code);
  }
}

Future<File> _engine(bool release, {required bool universal}) async {
  final exe = Platform.isWindows ? 'yfph-engine.exe' : 'yfph-engine';
  final profile = release ? 'release' : 'debug';
  final cargo = [
    'build',
    '--manifest-path',
    'rust/Cargo.toml',
    '-p',
    'yfph_engine',
    '--bin',
    'yfph-engine',
    if (release) '--release',
  ];
  if (!universal) {
    await _run('cargo', cargo);
    return File('rust/target/$profile/$exe');
  }
  const both = ['aarch64-apple-darwin', 'x86_64-apple-darwin'];
  for (final t in both) {
    await _run('cargo', [...cargo, '--target', t]);
  }
  await _run('lipo', [
    '-create',
    for (final t in both) 'rust/target/$t/$profile/$exe',
    '-output',
    'rust/target/$exe',
  ]);
  return File('rust/target/$exe');
}

Future<File> _screen(bool release) async {
  await _run('cargo', [
    'build',
    '--manifest-path',
    'rust/Cargo.toml',
    '-p',
    'yfph_screen',
    if (release) '--release',
  ]);
  return File('rust/target/${release ? 'release' : 'debug'}/yfph-screen');
}

Future<List<File>> _camera() async {
  const from = 'native/windows/vcam';
  final made = <File>[];
  for (final (arch, name) in [('x64', 'yfph_vcam.dll'), ('Win32', 'yfph_vcam32.dll')]) {
    final dir = 'build/vcam/$arch';
    await _run('cmake', ['-S', from, '-B', dir, '-A', arch]);
    await _run('cmake', ['--build', dir, '--config', 'Release']);
    made.add(File('$dir/Release/yfph_vcam.dll').copySync('build/vcam/$name'));
  }
  return made;
}

Future<Directory> _microphone() async {
  const dir = 'build/vmic';
  await _run('cmake', [
    '-S',
    'native/macos/vmic',
    '-B',
    dir,
    '-DCMAKE_BUILD_TYPE=Release',
    '-DCMAKE_OSX_ARCHITECTURES=arm64;x86_64',
    '-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0',
  ]);
  await _run('cmake', ['--build', dir, '--config', 'Release']);
  final made = Directory('$dir/yfph.driver');
  await _run('codesign', ['--force', '--sign', '-', made.path]);
  return made;
}

/// The folders of built apps where the engine is looked for.
List<Directory> _bundles(bool release) {
  final mode = release ? 'release' : 'debug';
  final big = release ? 'Release' : 'Debug';
  return [
    if (Platform.isLinux)
      for (final a in ['x64', 'arm64']) Directory('build/linux/$a/$mode/bundle'),
    if (Platform.isWindows)
      for (final a in ['x64', 'arm64']) Directory('build/windows/$a/runner/$big'),
    if (Platform.isMacOS) Directory('build/macos/Build/Products/$big/yfph.app/Contents/MacOS'),
  ].where((d) => d.existsSync()).toList();
}

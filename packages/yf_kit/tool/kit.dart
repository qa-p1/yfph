// Keeps every app's copy of the kit identical.
//
//   dart run tool/kit.dart stamp        after changing the kit: update KIT.lock
//   dart run tool/kit.dart check        in CI: fail if a copy was edited
//   dart run tool/kit.dart copy <app>   copy this kit into <app>/packages/yf_kit
import 'dart:convert';
import 'dart:io';

final _root = File.fromUri(Platform.script).parent.parent;
const _parts = [
  'lib',
  'fonts',
  'test',
  'tool',
  'README.md',
  'pubspec.yaml',
  'analysis_options.yaml',
];

List<File> _files() => [
  for (final part in _parts)
    if (FileSystemEntity.isDirectorySync('${_root.path}/$part'))
      ...Directory('${_root.path}/$part').listSync(recursive: true).whereType<File>()
    else
      File('${_root.path}/$part'),
]..sort((a, b) => _name(a).compareTo(_name(b)));

String _name(File f) => f.path.substring(_root.path.length + 1).replaceAll(r'\', '/');

String _hash() {
  var h = 0x811c9dc5;
  void add(List<int> bytes) {
    for (final b in bytes) {
      if (b == 13) continue; // Windows checkouts add carriage returns.
      h = ((h ^ b) * 0x01000193) & 0xffffffff;
    }
  }

  for (final f in _files()) {
    add(utf8.encode(_name(f)));
    add(f.readAsBytesSync());
  }
  return h.toRadixString(16).padLeft(8, '0');
}

void main(List<String> args) {
  final lock = File('${_root.path}/KIT.lock');
  switch (args) {
    case ['stamp']:
      lock.writeAsStringSync('${_hash()}\n');
      stdout.writeln('KIT.lock updated');
    case ['check']:
      if (lock.readAsStringSync().trim() == _hash()) {
        stdout.writeln('yf_kit: OK');
      } else {
        stderr.writeln('This copy of yf_kit was edited. Change it in yfdm and copy it back.');
        exitCode = 1;
      }
    case ['copy', final app]:
      final to = Directory('$app/packages/yf_kit')..createSync(recursive: true);
      for (final f in [..._files(), lock, File('${_root.path}/.gitignore')]) {
        final target = File('${to.path}/${_name(f)}')..parent.createSync(recursive: true);
        f.copySync(target.path);
      }
      stdout.writeln('Copied to ${to.path}');
    default:
      stderr.writeln('Usage: dart run tool/kit.dart stamp | check | copy <app folder>');
      exitCode = 64;
  }
}

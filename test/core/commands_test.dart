import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/commands.dart';

void main() {
  final fixturesDir = Directory('test/fixtures');

  test('every command fixture decodes and re-encodes to identical JSON', () {
    final files =
        fixturesDir
            .listSync()
            .whereType<File>()
            .where((f) => f.uri.pathSegments.last.startsWith('cmd_') && f.path.endsWith('.json'))
            .toList()
          ..sort((a, b) => a.path.compareTo(b.path));
    expect(files.length, greaterThanOrEqualTo(23));

    for (final file in files) {
      final raw = jsonDecode(file.readAsStringSync()) as Map<String, Object?>;
      final cmd = Command.fromJson(raw);
      expect(cmd, isNot(isA<UnknownCommand>()), reason: 'Failed tag for ${file.path}');
      expect(cmd.toJson(), equals(raw), reason: 'Roundtrip mismatch for ${file.path}');
    }
  });

  test('unknown command tag decodes to UnknownCommand and extra fields are ignored', () {
    final unknown = Command.fromJson(const {'t': 'future.cmd', 'x': 1});
    expect(unknown, isA<UnknownCommand>());

    final use = Command.fromJson(const {'t': 'device.use', 'id': 'pc-1', 'extra': 'ignored'});
    expect(use, const UseDevice('pc-1'));
  });
}

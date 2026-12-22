import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

void main() {
  test('check_imports passes on a clean tree', () async {
    final tmp = Directory.systemTemp.createTempSync('yfph_imports_clean_');
    addTearDown(() => tmp.deleteSync(recursive: true));

    File('${tmp.path}/lib/core/log.dart')
      ..createSync(recursive: true)
      ..writeAsStringSync('void logInfo(String s) { print(s); }\n');
    File('${tmp.path}/lib/core/models.dart')
      ..createSync(recursive: true)
      ..writeAsStringSync('class Device {}\n');
    File('${tmp.path}/lib/ui/widget.dart')
      ..createSync(recursive: true)
      ..writeAsStringSync("import 'package:yfph/core/models.dart';\nclass W {}\n");
    File('${tmp.path}/lib/phone/home/home.dart')
      ..createSync(recursive: true)
      ..writeAsStringSync("import 'package:yfph/ui/widget.dart';\nclass Home {}\n");
    File('${tmp.path}/lib/desk/home/home.dart')
      ..createSync(recursive: true)
      ..writeAsStringSync("import 'package:yfph/core/models.dart';\nclass PcHome {}\n");

    final res = await Process.run('dart', ['run', 'tool/check_imports.dart', tmp.path]);
    expect(res.exitCode, 0, reason: '${res.stdout}\n${res.stderr}');
  });

  test('check_imports fails when lib/ui imports lib/phone', () async {
    final tmp = Directory.systemTemp.createTempSync('yfph_imports_bad_ui_');
    addTearDown(() => tmp.deleteSync(recursive: true));

    File('${tmp.path}/lib/ui/bad.dart')
      ..createSync(recursive: true)
      ..writeAsStringSync("import 'package:yfph/phone/home/home.dart';\nclass Bad {}\n");

    final res = await Process.run('dart', ['run', 'tool/check_imports.dart', tmp.path]);
    expect(res.exitCode, 1);
    expect('${res.stdout}${res.stderr}', contains('bad.dart:1'));
  });

  test('check_imports fails when lib/phone imports lib/desk or uses print', () async {
    final tmp = Directory.systemTemp.createTempSync('yfph_imports_bad_cross_');
    addTearDown(() => tmp.deleteSync(recursive: true));

    File('${tmp.path}/lib/phone/bad.dart')
      ..createSync(recursive: true)
      ..writeAsStringSync(
        "import 'package:yfph/desk/home/home.dart';\nvoid f() { print('no'); }\n",
      );

    final res = await Process.run('dart', ['run', 'tool/check_imports.dart', tmp.path]);
    expect(res.exitCode, 1);
    final out = '${res.stdout}${res.stderr}';
    expect(out, contains('bad.dart:1'));
    expect(out, contains('bad.dart:2'));
  });

  test('check_imports passes on the repository tree', () async {
    final res = await Process.run('dart', ['run', 'tool/check_imports.dart']);
    expect(res.exitCode, 0, reason: '${res.stdout}\n${res.stderr}');
  });
}

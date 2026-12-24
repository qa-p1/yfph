import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/licences.dart';
import 'package:yfph/desk/auto/terminal_word.dart';

void main() {
  test('the word is yfph where the terminal knows it, and else the place of yfph', () {
    final dir = Directory.systemTemp.createTempSync('yfph-word-');
    addTearDown(() => dir.deleteSync(recursive: true));
    File('${dir.path}/yfph').createSync();
    String word(Map<String, String> env, String app) =>
        terminalWord(env: env, app: app, windows: false);
    expect(word({'PATH': '/nowhere:${dir.path}'}, '/x/yfph'), 'yfph');
    expect(word({'PATH': '/nowhere'}, '/opt/yfph/yfph'), '/opt/yfph/yfph-engine');
    expect(word({'PATH': '/nowhere'}, '/My Apps/yfph'), '"/My Apps/yfph-engine"');
    expect(
      word({'PATH': '', 'APPIMAGE': '/home/me/yfph.AppImage'}, '/tmp/.mount/yfph'),
      '/home/me/yfph.AppImage',
    );
  });

  test('the licences of the models, fonts and Rust libraries are in the app', () {
    final all = readLicences(File('assets/about/licences.txt').readAsStringSync());
    final names = {for (final e in all) ...e.packages};
    expect(names, contains('Font: Bricolage Grotesque'));
    expect(names.where((n) => n.startsWith('Models: ')), hasLength(3));
    // Every library that is built in. After a change of Cargo.lock: tool/licences.py.
    for (final n in ['str0m', 'snow', 'whisper-rs', 'tiny-skia']) {
      final lib = RegExp('\\b$n \\d');
      expect(
        all.any(
          (e) => e.packages.any(lib.hasMatch) || e.paragraphs.any((p) => lib.hasMatch(p.text)),
        ),
        isTrue,
        reason: n,
      );
    }
    for (final e in all) {
      expect(e.paragraphs, isNotEmpty, reason: '${e.packages}');
    }
  });
}

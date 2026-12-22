import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:yfph/core/store.dart';

void main() {
  test('JsonStore writes atomically and preserves old file if stopped before rename', () async {
    final dir = Directory.systemTemp.createTempSync('yfph_store_atomic_');
    addTearDown(() => dir.deleteSync(recursive: true));
    final file = File('${dir.path}/settings.json');
    final store = JsonStore(file);

    await store.write(const {'version': 1, 'theme': 'light'});
    expect(await store.read(), equals(const {'version': 1, 'theme': 'light'}));

    await store.write(const {'version': 2, 'theme': 'dark'}, stopBeforeRenameForTest: true);
    expect(await store.read(), equals(const {'version': 1, 'theme': 'light'}));
  });

  test('JsonStore renames unreadable file to .broken and returns null', () async {
    final dir = Directory.systemTemp.createTempSync('yfph_store_broken_');
    addTearDown(() => dir.deleteSync(recursive: true));
    final file = File('${dir.path}/deck.json');
    await file.writeAsString('{ not valid json');

    File? reported;
    final store = JsonStore(file, onBroken: (f) => reported = f);
    final result = await store.read();

    expect(result, isNull);
    expect(await file.exists(), isFalse);
    final broken = File('${dir.path}/deck.json.broken');
    expect(await broken.exists(), isTrue);
    expect(reported?.path, broken.path);
  });
}

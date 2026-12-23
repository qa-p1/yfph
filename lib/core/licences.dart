import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:yfph/core/log.dart';

/// The licences of everything that is no Dart package: `tool/licences.py` writes the file. Flutter
/// adds those of the Dart packages, and its licence page shows all of them.
Stream<LicenseEntry> ourLicences() async* {
  final String all;
  try {
    all = await rootBundle.loadString('assets/about/licences.txt');
  } on Object catch (e) {
    YfLog.error('about', 'the list of licences is not in the app: $e');
    return;
  }
  yield* Stream.fromIterable(readLicences(all));
}

/// `== name, name`, then the text up to the next such line.
List<LicenseEntry> readLicences(String all) {
  final out = <LicenseEntry>[];
  List<String>? names;
  final text = <String>[];
  void done() {
    if (names != null) out.add(LicenseEntryWithLineBreaks(names, text.join('\n').trim()));
    text.clear();
  }

  for (final line in all.split('\n')) {
    if (line.startsWith('== ')) {
      done();
      names = line.substring(3).split(', ');
    } else {
      text.add(line);
    }
  }
  done();
  return out;
}

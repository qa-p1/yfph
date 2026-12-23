import 'dart:io';

/// Writes `lib/ui/icon_names.dart`: every icon of the kit by its name, for pictures that a person
/// picks (deck buttons, sounds, presets). Run it again when the kit gets new icons.
void main() {
  final kit = File('packages/yf_kit/lib/src/icons.dart').readAsStringSync();
  final names = {
    for (final m in RegExp(r'static const (?:IconData )?(\w+)\s*=').allMatches(kit)) m[1]!,
  }.where((n) => !n.startsWith('_')).toList()..sort();
  final out = StringBuffer()
    ..writeln("import 'package:flutter/widgets.dart';")
    ..writeln("import 'package:yf_kit/yf_kit.dart';")
    ..writeln()
    ..writeln('// Written by `dart run tool/icons.dart`.')
    ..writeln()
    ..writeln('/// Every icon by its name.')
    ..writeln('const Map<String, IconData> allIcons = {');
  for (final n in names) {
    out.writeln("  '$n': Ph.$n,");
  }
  out.writeln('};');
  File('lib/ui/icon_names.dart').writeAsStringSync(out.toString());
}

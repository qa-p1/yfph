import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

/// One voice, with the same names as `assets/voices.json` and the computer use.
typedef Voice = Map<String, Object?>;

const Voice plainVoice = {
  'id': 'me',
  'name': 'Me',
  'subtitle': 'Your own voice',
  'icon': 'user',
  'pitch': 0,
  'size': 0.5,
  'echo': 0.0,
  'grit': 0.0,
  'ring_hz': 0,
  'band': null,
  'tune': false,
};

final voicesProvider = FutureProvider<List<Voice>>((ref) async {
  final raw = jsonDecode(await rootBundle.loadString('assets/voices.json')) as List<Object?>;
  return [
    for (final v in raw)
      if (v is Map) {for (final e in v.entries) '${e.key}': e.value},
  ];
});

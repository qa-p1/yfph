import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:yfph/core/models.dart';

/// The keys of one program, by what they do, as USB codes.
class AppKeys {
  const AppKeys({
    required this.id,
    required this.name,
    required this.ids,
    required this.titles,
    required this.bySystem,
    this.jump,
  });

  factory AppKeys.fromJson(Map<String, Object?> j) {
    List<String> words(String k) => [
      for (final w in j[k] as List<Object?>? ?? const []) '$w'.toLowerCase(),
    ];
    Map<String, List<int>> keys(String k) => {
      for (final e in (j[k] as Map<String, Object?>? ?? const {}).entries)
        e.key: [for (final c in e.value! as List<Object?>) (c! as num).toInt()],
    };
    return AppKeys(
      id: '${j['id']}',
      name: '${j['name']}',
      ids: words('match_ids'),
      titles: words('match_titles'),
      jump: j['jump'] as String?,
      bySystem: {
        DeviceKind.windows: keys('windows'),
        DeviceKind.macos: keys('macos'),
        DeviceKind.linux: keys('linux'),
      },
    );
  }

  final String id;
  final String name;
  final List<String> ids;
  final List<String> titles;
  final Map<DeviceKind, Map<String, List<int>>> bySystem;

  /// How far `second_fwd` goes where it is no whole second, like "5 frames".
  final String? jump;

  /// Empty when the program does not exist for that system.
  Map<String, List<int>> on(DeviceKind? kind) => bySystem[kind ?? DeviceKind.windows] ?? const {};
}

/// All programs of `assets/shortcuts.json`.
class ShortcutBook {
  const ShortcutBook(this.apps);

  factory ShortcutBook.parse(String raw) {
    final j = jsonDecode(raw) as Map<String, Object?>;
    return ShortcutBook([
      for (final a in j['apps']! as List<Object?>) AppKeys.fromJson(a! as Map<String, Object?>),
    ]);
  }

  static Future<ShortcutBook> load(AssetBundle from) async =>
      ShortcutBook.parse(await from.loadString('assets/shortcuts.json'));

  final List<AppKeys> apps;

  AppKeys? byId(String id) => apps.where((a) => a.id == id).firstOrNull;

  /// The program in front. A call in a browser tab counts as the call, not as the browser.
  AppKeys? inFront(ComputerInfo? c) {
    final id = c?.frontApp?.toLowerCase() ?? '';
    final name = c?.frontAppName?.toLowerCase() ?? '';
    if (id.isEmpty && name.isEmpty) return null;
    bool titled(AppKeys a) => name.isNotEmpty && a.titles.any(name.contains);
    final meet = byId('meet');
    if (meet != null && titled(meet)) return meet;
    return apps.where((a) => a.ids.contains(id) || a.name.toLowerCase() == name).firstOrNull ??
        apps.where(titled).firstOrNull;
  }
}

/// What works in nearly every program.
Map<String, List<int>> everywhere(DeviceKind? kind) {
  final main = kind == DeviceKind.macos ? 0xE3 : 0xE0;
  return {
    'undo': [main, 0x1D],
    'redo': kind == DeviceKind.macos ? [main, 0xE1, 0x1D] : [main, 0x1C],
    'copy': [main, 0x06],
    'paste': [main, 0x19],
    'cut_text': [main, 0x1B],
    'all': [main, 0x04],
    'find': [main, 0x09],
    'save': [main, 0x16],
  };
}

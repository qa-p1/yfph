import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:package_info_plus/package_info_plus.dart';
import 'package:permission_handler/permission_handler.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/backup.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// Help article loaded from `assets/help.json`.
class HelpEntry {
  const HelpEntry({
    required this.id,
    required this.problem,
    required this.system,
    required this.setupId,
    required this.steps,
  });

  final String id;
  final String problem;
  final String system;
  final String setupId;
  final List<String> steps;

  static List<HelpEntry> parseList(String rawJson) {
    final decoded = jsonDecode(rawJson) as Map<String, Object?>;
    final items = decoded['items'] as List<Object?>? ?? const [];
    return [
      for (final item in items.whereType<Map<Object?, Object?>>())
        HelpEntry(
          id: item['id'] as String? ?? '',
          problem: item['problem'] as String? ?? '',
          system: item['system'] as String? ?? 'all',
          setupId: item['setup_id'] as String? ?? '',
          steps: [for (final s in (item['steps'] as List<Object?>? ?? const [])) s.toString()],
        ),
    ];
  }
}

/// Settings, backup and help (`Settings.png`). Every switch here is read by something:
/// `prefer` and `reconnect` by the phone's core, the looks by `app.dart`, battery and heat by
/// `phone_media.dart`, dimming by the camera page and `ask_new` by the pairing page.
class SettingsScreen extends ConsumerStatefulWidget {
  const SettingsScreen({super.key, this.onExportBackup, this.onImportBackup});

  final Future<void> Function(Uint8List zipBytes)? onExportBackup;
  final Future<Uint8List?> Function()? onImportBackup;

  @override
  ConsumerState<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends ConsumerState<SettingsScreen> {
  static const _ways = {
    'auto': ('Automatic', 'The cable when there is one, else Wi-Fi'),
    'cable': ('Cable only', 'Never over Wi-Fi'),
    'wifi': ('Wi-Fi only', 'The cable only charges'),
  };
  static const _sizes = {
    'normal': ('Normal', 'As set in your phone'),
    'large': ('Large', 'A bit bigger than in your phone'),
    'larger': ('Extra large', 'For reading from further away'),
  };

  Future<void> _choose(
    String key,
    String title,
    IconData icon,
    Map<String, (String, String)> all,
    String now,
  ) => showYfSheet<void>(
    context,
    builder: (context) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.s,
      children: [
        Text(title, style: YfType.heading.copyWith(color: context.yf.ink)),
        for (final e in all.entries)
          YfRow(
            icon: icon,
            title: e.value.$1,
            detail: e.value.$2,
            trailing: e.key == now
                ? Icon(Ph.check, color: context.yf.accent, semanticLabel: 'Chosen')
                : const SizedBox.shrink(),
            onTap: () {
              ref.keep(key, e.key);
              Navigator.of(context).pop();
            },
          ),
      ],
    ),
  );

  static Uint8List _json(Object? v) => Uint8List.fromList(utf8.encode(jsonEncode(v)));

  Future<void> _export() async {
    final s = ref.read(coreProvider).now;
    final zip = YfphBackup.encodeZip({
      'presets.json': _json([for (final p in s.presets) p.toJson()]),
      'deck.json': _json(s.deck.toJson()),
      'settings.json': _json({
        for (final e in s.settings.entries)
          // How to wake a computer belongs to this home only.
          if (!e.key.startsWith('wake.')) e.key: e.value,
      }),
    });
    final own = widget.onExportBackup;
    if (own != null) return own(zip);
    final day = DateTime.now().toIso8601String().substring(0, 10);
    final ok = await saveBytes(context, 'yfph $day.yfph', zip);
    if (ok && mounted && s.me.kind.isComputer) say(context, 'Saved. Pairings are not in it.');
  }

  Future<void> _import() async {
    final core = ref.read(coreProvider);
    final bytes = widget.onImportBackup != null
        ? await widget.onImportBackup!()
        : (await pickFile())?.bytes;
    if (bytes == null || !mounted) return;
    var parts = const <String, Uint8List>{};
    Object? read(String name) =>
        parts.containsKey(name) ? jsonDecode(utf8.decode(parts[name]!)) : null;
    try {
      parts = YfphBackup.decodeZip(bytes);
      if (parts.isEmpty) throw const FormatException('empty');
    } on Object {
      say(context, 'That is not a yfph backup file');
      return;
    }
    if (!await ask(
      context,
      title: 'Use this backup?',
      detail: 'Your presets, deck and settings are replaced by those in the file.',
      yes: 'Use it',
    )) {
      return;
    }
    if (!mounted) return;
    final ok = await tryIt(context, () async {
      Map<String, Object?> map(Object? v) =>
          v is Map ? {for (final e in v.entries) '${e.key}': e.value} : const {};
      if (read('settings.json') case final Map<Object?, Object?> m) {
        await core.run(SaveSettings(map(m)));
      }
      if (read('presets.json') case final List<Object?> l) {
        await core.run(
          SavePresets([
            for (final e in l)
              if (e is Map) Preset.fromJson(map(e)),
          ]),
        );
      }
      if (read('deck.json') case final Map<Object?, Object?> m
          when ref.read(reachableProvider) != null) {
        await core.run(SaveDeck(Deck.fromJson(map(m))));
      }
    });
    if (ok && mounted) {
      say(
        context,
        ref.read(reachableProvider) == null
            ? 'Done. Connect the computer and import again for the deck.'
            : 'Your backup is in use',
      );
    }
  }

  Future<void> _help() async {
    final raw = await rootBundle.loadString('assets/help.json');
    if (!mounted) return;
    final s = ref.read(coreProvider).now;
    final pc = s.me.kind.isComputer
        ? s.me
        : s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final all = [
      for (final e in HelpEntry.parseList(raw))
        if (pc == null || e.system == 'all' || e.system == pc.kind.wire) e,
    ];
    await showYfSheet<void>(
      context,
      builder: (_) => HelpSheet(items: all, onFix: _fix),
    );
  }

  Future<void> _fix(String id) async {
    final core = ref.read(coreProvider);
    if (core.now.me.kind.isComputer) {
      await tryIt(context, () => core.run(RunSetup(id)));
    } else if (await tryIt(context, () => core.ask('setup', {'id': id})) && mounted) {
      say(context, 'Look at your computer: it shows the next step');
    }
  }

  Future<void> _about() async {
    var version = '1.0.0';
    try {
      version = (await PackageInfo.fromPlatform()).version;
    } on Object {
      // Only the number is missing then.
    }
    if (!mounted) return;
    await showYfSheet<void>(
      context,
      builder: (context) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('yfph $version', style: YfType.heading.copyWith(color: context.yf.ink)),
          Text(
            'Free and open source. It talks only to the devices you pair, over your own network or '
            'cable, and everything it sends is encrypted.',
            style: YfType.body.copyWith(color: context.yf.inkSoft),
          ),
          YfQuietButton(
            icon: Ph.scroll,
            label: 'Licences of what it is made of',
            onTap: () => showLicensePage(
              context: context,
              applicationName: 'yfph',
              applicationVersion: version,
            ),
          ),
        ],
      ),
    );
  }

  Widget _switch(IconData icon, String title, String key, {String? detail}) => YfSwitchRow(
    icon: icon,
    title: title,
    detail: detail,
    value: ref.kept(key, true),
    onChanged: (v) => ref.keep(key, v),
  );

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final prefer = ref.kept('prefer', 'auto');
    final way = _ways[prefer] ?? _ways['auto']!;
    final size = ref.kept('text_size', 'normal');

    return YfPage(
      title: 'Settings',
      children: [
        const YfSection('Connection'),
        YfCard.rows([
          YfRow(
            icon: Ph.wifiHigh,
            title: 'Prefer',
            detail: way.$2,
            trailing: YfPill(way.$1, accent: true),
            onTap: () => unawaited(_choose('prefer', 'Connect over', Ph.wifiHigh, _ways, prefer)),
          ),
          _switch(Ph.arrowsClockwise, 'Reconnect by itself', 'reconnect'),
          _switch(Ph.lock, 'Ask before a new computer connects', 'ask_new'),
        ]),
        const YfSection('This phone'),
        YfCard.rows([
          _switch(Ph.batteryLow, 'Go easy on battery below 20%', 'save_battery'),
          _switch(Ph.thermometer, 'Lower quality when hot', 'cool_when_hot'),
          _switch(Ph.moon, 'Dim the screen while in use', 'dim_in_use'),
          YfRow(
            icon: Ph.handTap,
            title: 'Permissions',
            detail: 'Camera, mic, local network, Bluetooth',
            onTap: () => unawaited(
              showYfSheet<void>(context, builder: (_) => PermissionsSheet(kind: ref.live.me.kind)),
            ),
          ),
        ]),
        const YfSection('Look'),
        YfSegmented<String>(
          values: const ['system', 'light', 'dark'],
          labels: const ['System', 'Light', 'Dark'],
          value: ref.kept('theme', 'system'),
          onChanged: (v) => ref.keep('theme', v),
        ),
        YfCard.rows([
          YfRow(
            icon: Ph.textAa,
            title: 'Text size',
            detail: (_sizes[size] ?? _sizes['normal']!).$1,
            onTap: () => unawaited(_choose('text_size', 'Text size', Ph.textAa, _sizes, size)),
          ),
          _switch(Ph.vibrate, 'Haptics', 'haptics', detail: 'Small ticks under your finger'),
        ]),
        const YfSection('Backup'),
        YfCard.rows([
          YfRow(
            icon: Ph.uploadSimple,
            title: 'Export presets, decks and layouts',
            detail: 'One file, any device',
            onTap: () => unawaited(_export()),
          ),
          YfRow(icon: Ph.downloadSimple, title: 'Import', onTap: () => unawaited(_import())),
        ]),
        YfCard.rows([
          YfRow(
            icon: Ph.question,
            title: 'Help and fixes',
            detail: '“My webcam isn’t showing up”',
            onTap: () => unawaited(_help()),
          ),
          YfRow(
            icon: Ph.info,
            title: 'About',
            detail: 'yfph 1.0, free and open source',
            onTap: () => unawaited(_about()),
          ),
        ]),
        Text(
          'No account. No ads. No tracking.',
          textAlign: TextAlign.center,
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
      ],
    );
  }
}

/// The problems that people have, with the exact fix.
class HelpSheet extends StatelessWidget {
  const HelpSheet({super.key, required this.items, required this.onFix});

  final List<HelpEntry> items;
  final Future<void> Function(String setupId) onFix;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Help and fixes', style: YfType.heading.copyWith(color: p.ink)),
        for (final item in items)
          YfCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.s,
              children: [
                Text(item.problem, style: YfType.title.copyWith(color: p.ink)),
                for (final (i, step) in item.steps.indexed)
                  Text('${i + 1}. $step', style: YfType.body.copyWith(color: p.inkSoft)),
                if (item.setupId.isNotEmpty)
                  YfQuietButton(
                    label: 'Fix it for me',
                    icon: Ph.wrench,
                    onTap: () {
                      Navigator.of(context).pop();
                      unawaited(onFix(item.setupId));
                    },
                  ),
              ],
            ),
          ),
      ],
    );
  }
}

/// What yfph may use on this phone, as it really is, with the way to change it.
class PermissionsSheet extends StatefulWidget {
  const PermissionsSheet({super.key, required this.kind});

  final DeviceKind kind;

  @override
  State<PermissionsSheet> createState() => _PermissionsSheetState();
}

class _PermissionsSheetState extends State<PermissionsSheet> {
  static const _all = [
    (Permission.camera, Ph.videoCamera, 'Camera', 'Webcam, scanning and pairing'),
    (Permission.microphone, Ph.microphone, 'Microphone', 'Mic, dictation and watching'),
    (Permission.bluetoothConnect, Ph.bluetooth, 'Bluetooth', 'Mouse and keyboard without yfph'),
    (Permission.notification, Ph.bell, 'Notifications', 'Shows that the camera or mic is on'),
  ];
  final _now = <Permission, PermissionStatus>{};

  @override
  void initState() {
    super.initState();
    unawaited(_look());
  }

  Future<void> _look() async {
    for (final (what, _, _, _) in _all) {
      try {
        _now[what] = await what.status;
      } on Object {
        continue;
      }
    }
    if (mounted) setState(() {});
  }

  Future<void> _change(Permission what) async {
    final s = _now[what];
    if (s == null || s.isGranted || s.isPermanentlyDenied || s.isRestricted) {
      await openAppSettings();
    } else {
      await what.request();
    }
    await _look();
  }

  @override
  Widget build(BuildContext context) {
    final ios = widget.kind == DeviceKind.ios;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Permissions', style: YfType.heading.copyWith(color: context.yf.ink)),
        YfCard.rows([
          for (final (what, icon, name, why) in _all)
            if (!ios || what != Permission.bluetoothConnect)
              YfRow(
                icon: icon,
                title: name,
                detail: why,
                trailing: InlineButton(
                  label: (_now[what]?.isGranted ?? false) ? 'Allowed' : 'Allow',
                  onTap: () => unawaited(_change(what)),
                ),
              ),
          if (ios)
            YfRow(
              icon: Ph.wifiHigh,
              title: 'Local network',
              detail: 'Finds and reaches your computer',
              trailing: InlineButton(label: 'Check', onTap: () => unawaited(openAppSettings())),
            ),
        ]),
        Text(
          'yfph asks for each one when you first use it, and works without the others.',
          style: YfType.caption.copyWith(color: context.yf.inkSoft),
        ),
      ],
    );
  }
}

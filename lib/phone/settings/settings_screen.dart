import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/backup.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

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

/// Phone & desktop Settings and Help screen (`Settings.png`).
class SettingsScreen extends ConsumerStatefulWidget {
  const SettingsScreen({super.key, this.onExportBackup, this.onImportBackup});

  final Future<void> Function(Uint8List zipBytes)? onExportBackup;
  final Future<Uint8List?> Function()? onImportBackup;

  @override
  ConsumerState<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends ConsumerState<SettingsScreen> {
  String _prefer = 'Auto';
  bool _reconnect = true;
  bool _askNew = true;
  bool _saveBattery = true;
  bool _coolWhenHot = true;
  bool _dimInUse = true;
  String _theme = 'system';
  String _language = 'English';
  String _textSize = 'Normal';
  bool _haptics = true;

  static const _preferModes = ['Auto', 'USB first', 'Wi-Fi only'];
  static const _textSizes = ['Normal', 'Large', 'Extra large'];

  void _saveSettings(CoreApi core) {
    core.run(
      SaveSettings({
        'prefer': _prefer,
        'reconnect': _reconnect,
        'ask_new': _askNew,
        'save_battery': _saveBattery,
        'cool_when_hot': _coolWhenHot,
        'dim_in_use': _dimInUse,
        'theme': _theme,
        'language': _language,
        'text_size': _textSize,
        'haptics': _haptics,
      }),
    );
  }

  Future<void> _export(BuildContext context, CoreState state) async {
    final zip = YfphBackup.encodeZip({
      'presets.json': Uint8List.fromList(
        utf8.encode(jsonEncode([for (final p in state.presets) p.toJson()])),
      ),
      'deck.json': Uint8List.fromList(utf8.encode(jsonEncode(state.deck.toJson()))),
      'settings.json': Uint8List.fromList(
        utf8.encode(
          jsonEncode({
            'prefer': _prefer,
            'reconnect': _reconnect,
            'theme': _theme,
            'text_size': _textSize,
            'haptics': _haptics,
          }),
        ),
      ),
    });
    if (widget.onExportBackup != null) {
      await widget.onExportBackup!(zip);
    }
    if (!context.mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text('Backup ready (${zip.length} bytes, keys and trusted devices excluded).'),
      ),
    );
  }

  Future<void> _import(BuildContext context, CoreApi core) async {
    final bytes = await widget.onImportBackup?.call();
    if (bytes == null) {
      if (context.mounted) {
        ScaffoldMessenger.of(context)
            .showSnackBar(const SnackBar(content: Text('Choose a .yfph backup file to import.')));
      }
      return;
    }
    final entries = YfphBackup.decodeZip(bytes);
    if (entries.containsKey('presets.json')) {
      final list = jsonDecode(utf8.decode(entries['presets.json']!)) as List<Object?>;
      final presets = [
        for (final item in list.whereType<Map<Object?, Object?>>())
          Preset.fromJson({for (final e in item.entries) e.key.toString(): e.value}),
      ];
      await core.run(SavePresets(presets));
    }
    if (entries.containsKey('deck.json')) {
      final map = jsonDecode(utf8.decode(entries['deck.json']!)) as Map<Object?, Object?>;
      await core.run(
        SaveDeck(Deck.fromJson({for (final e in map.entries) e.key.toString(): e.value})),
      );
    }
    if (context.mounted) {
      ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('Backup imported.')));
    }
  }

  Future<void> _openHelp(BuildContext context, CoreApi core, CoreState state) async {
    String raw;
    try {
      raw = await rootBundle.loadString('assets/help.json');
    } catch (_) {
      raw = File('assets/help.json').existsSync()
          ? File('assets/help.json').readAsStringSync()
          : '{"items":[]}';
    }
    final all = HelpEntry.parseList(raw);
    final activeOs =
        state.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.kind.wire ??
        state.me.kind.wire;
    final filtered = all.where((e) => e.system == 'all' || e.system == activeOs).toList();
    if (!context.mounted) return;

    await showYfSheet<void>(
      context,
      builder: (ctx) => SizedBox(
        height: 440,
        child: ListView(
          children: [
            Text('Help and fixes', style: YfType.heading.copyWith(color: ctx.yf.ink)),
            const SizedBox(height: YfSpace.m),
            for (final item in filtered) ...[
              YfCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.s,
                  children: [
                    Text(item.problem, style: YfType.title.copyWith(color: ctx.yf.ink)),
                    for (var i = 0; i < item.steps.length; i++)
                      Text(
                        '${i + 1}. ${item.steps[i]}',
                        style: YfType.body.copyWith(color: ctx.yf.inkSoft),
                      ),
                    if (item.setupId.isNotEmpty)
                      Align(
                        alignment: Alignment.centerLeft,
                        child: YfQuietButton(
                          label: 'Run setup check',
                          icon: Ph.wrench,
                          onTap: () {
                            core.run(RunSetup(item.setupId));
                            Navigator.of(ctx).pop();
                          },
                        ),
                      ),
                  ],
                ),
              ),
              const SizedBox(height: YfSpace.m),
            ],
          ],
        ),
      ),
    );
  }

  Future<void> _openAbout(BuildContext context) async {
    await showYfSheet<void>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('About yfph', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          Text(
            'yfph 1.0.0 — free, private, open-source peripheral hub (MIT licence). '
            'Talks only to paired devices on your own network or USB cable.',
            style: YfType.body.copyWith(color: ctx.yf.inkSoft),
          ),
        ],
      ),
    );
  }

  Future<void> _openPermissions(BuildContext context) async {
    await showYfSheet<void>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Permissions', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          YfCard.rows(const [
            YfRow(icon: Ph.videoCamera, title: 'Camera', detail: 'Used for Webcam and QR scan'),
            YfRow(icon: Ph.microphone, title: 'Microphone', detail: 'Used for Mic and Dictate'),
            YfRow(icon: Ph.wifiHigh, title: 'Local network', detail: 'Finds your computer'),
            YfRow(icon: Ph.bluetooth, title: 'Bluetooth', detail: 'No-install mode on Android'),
          ]),
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;

    return YfPage(
      title: 'Settings',
      children: [
        const YfSection('Connection'),
        YfCard.rows([
          YfRow(
            icon: Ph.wifiHigh,
            title: 'Prefer',
            detail: 'USB, then Wi-Fi, then hotspot',
            trailing: YfPill(_prefer, accent: true),
            onTap: () {
              setState(() {
                final idx = (_preferModes.indexOf(_prefer) + 1) % _preferModes.length;
                _prefer = _preferModes[idx];
              });
              _saveSettings(core);
            },
          ),
          YfSwitchRow(
            icon: Ph.arrowsClockwise,
            title: 'Reconnect by itself',
            value: _reconnect,
            onChanged: (v) {
              setState(() => _reconnect = v);
              _saveSettings(core);
            },
          ),
          YfSwitchRow(
            icon: Ph.lock,
            title: 'Ask before a new computer connects',
            value: _askNew,
            onChanged: (v) {
              setState(() => _askNew = v);
              _saveSettings(core);
            },
          ),
        ]),
        const YfSection('This phone'),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.batteryLow,
            title: 'Go easy on battery below 20%',
            value: _saveBattery,
            onChanged: (v) {
              setState(() => _saveBattery = v);
              _saveSettings(core);
            },
          ),
          YfSwitchRow(
            icon: Ph.thermometer,
            title: 'Lower quality when hot',
            value: _coolWhenHot,
            onChanged: (v) {
              setState(() => _coolWhenHot = v);
              _saveSettings(core);
            },
          ),
          YfSwitchRow(
            icon: Ph.moon,
            title: 'Dim the screen while in use',
            value: _dimInUse,
            onChanged: (v) {
              setState(() => _dimInUse = v);
              _saveSettings(core);
            },
          ),
          YfRow(
            icon: Ph.handTap,
            title: 'Permissions',
            detail: 'Camera, mic, local network, Bluetooth',
            onTap: () => _openPermissions(context),
          ),
        ]),
        const YfSection('Look'),
        YfSegmented<String>(
          values: const ['system', 'light', 'dark'],
          labels: const ['System', 'Light', 'Dark'],
          value: _theme,
          onChanged: (v) {
            setState(() => _theme = v);
            _saveSettings(core);
          },
        ),
        YfCard.rows([
          YfRow(
            icon: Ph.translate,
            title: 'Language',
            detail: _language,
            onTap: () {
              setState(() => _language = _language == 'English' ? 'English (US)' : 'English');
              _saveSettings(core);
            },
          ),
          YfRow(
            icon: Ph.textAa,
            title: 'Text size',
            detail: _textSize,
            onTap: () {
              setState(() {
                final idx = (_textSizes.indexOf(_textSize) + 1) % _textSizes.length;
                _textSize = _textSizes[idx];
              });
              _saveSettings(core);
            },
          ),
          YfSwitchRow(
            icon: Ph.vibrate,
            title: 'Haptics',
            value: _haptics,
            onChanged: (v) {
              setState(() => _haptics = v);
              _saveSettings(core);
            },
          ),
        ]),
        const YfSection('Backup'),
        YfCard.rows([
          YfRow(
            icon: Ph.uploadSimple,
            title: 'Export presets, decks and layouts',
            detail: 'One file, any device',
            onTap: () => _export(context, state),
          ),
          YfRow(icon: Ph.downloadSimple, title: 'Import', onTap: () => _import(context, core)),
        ]),
        YfCard.rows([
          YfRow(
            icon: Ph.question,
            title: 'Help and fixes',
            detail: '“My webcam isn’t showing up”',
            onTap: () => _openHelp(context, core, state),
          ),
          YfRow(
            icon: Ph.info,
            title: 'About',
            detail: 'yfph 1.0, free and open source',
            onTap: () => _openAbout(context),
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

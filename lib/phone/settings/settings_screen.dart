import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:permission_handler/permission_handler.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Settings, backup and help (`Settings.png`). Every switch here is read by something:
/// `prefer` and `reconnect` by the phone's core, the looks by `app.dart`, battery and heat by
/// `phone_media.dart`, dimming by the camera page and `ask_new` by the pairing page.
class SettingsScreen extends ConsumerStatefulWidget {
  const SettingsScreen({super.key, this.onExportBackup, this.onImportBackup});

  final BackupOut? onExportBackup;
  final BackupIn? onImportBackup;

  @override
  ConsumerState<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends ConsumerState<SettingsScreen>
    with SettingsActions<SettingsScreen> {
  @override
  BackupOut? get onExportBackup => widget.onExportBackup;
  @override
  BackupIn? get onImportBackup => widget.onImportBackup;

  static const _ways = {
    'auto': ('Automatic', 'The cable when there is one, else Wi-Fi'),
    'cable': ('Cable only', 'Never over Wi-Fi'),
    'wifi': ('Wi-Fi only', 'The cable only charges'),
  };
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
            onTap: () => unawaited(choose('prefer', 'Connect over', Ph.wifiHigh, _ways, prefer)),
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
            detail: (SettingsActions.textSizes[size] ?? SettingsActions.textSizes['normal']!).$1,
            onTap: () => unawaited(
              choose('text_size', 'Text size', Ph.textAa, SettingsActions.textSizes, size),
            ),
          ),
          _switch(Ph.vibrate, 'Haptics', 'haptics', detail: 'Small ticks under your finger'),
        ]),
        const YfSection('Backup'),
        YfCard.rows([
          YfRow(
            icon: Ph.uploadSimple,
            title: 'Export presets, decks and layouts',
            detail: 'One file, any device',
            onTap: () => unawaited(exportBackup()),
          ),
          YfRow(icon: Ph.downloadSimple, title: 'Import', onTap: () => unawaited(importBackup())),
        ]),
        YfCard.rows([
          YfRow(
            icon: Ph.question,
            title: 'Help and fixes',
            detail: '“My webcam isn’t showing up”',
            onTap: () => unawaited(showHelp()),
          ),
          YfRow(
            icon: Ph.info,
            title: 'About',
            detail: 'yfph 1.0, free and open source',
            onTap: () => unawaited(showAbout()),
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

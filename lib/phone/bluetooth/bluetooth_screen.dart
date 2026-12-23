import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:permission_handler/permission_handler.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/bluetooth_keyboard.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// The phone as a normal Bluetooth keyboard and mouse (`Bluetooth.png`, Android only).
class BluetoothScreen extends ConsumerStatefulWidget {
  const BluetoothScreen({super.key});

  @override
  ConsumerState<BluetoothScreen> createState() => _BluetoothScreenState();
}

class _BluetoothScreenState extends ConsumerState<BluetoothScreen> {
  String? _joining;

  BluetoothKeyboard get _keyboard => ref.read(bluetoothProvider.notifier).keyboard;

  Future<void> _switch(bool on) async {
    if (!on) return _keyboard.hide();
    await _keyboard.show();
    if (_keyboard.state != HidState.denied) return;
    final got = await [Permission.bluetoothConnect, Permission.bluetoothAdvertise].request();
    if (got.values.every((s) => s.isGranted)) await _keyboard.show();
  }

  Future<void> _use(HidLink to) async {
    setState(() => _joining = to.address);
    final asked = await _keyboard.connect(to);
    // The answer comes as a change of the list, or not at all.
    if (asked) await Future<void>.delayed(const Duration(seconds: 8));
    if (!mounted) return;
    setState(() => _joining = null);
    if (ref.read(bluetoothProvider).inUse?.address != to.address) {
      say(context, '${to.name} did not answer. Pair with this phone again from its own settings.');
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final now = ref.watch(bluetoothProvider);
    final android = ref.live.me.kind == DeviceKind.android;
    final why = switch (now.state) {
      _ when !android => (
        'Android only',
        'iPhone and iPad do not let apps act as a Bluetooth keyboard.',
      ),
      HidState.byMaker => (
        'Your phone’s maker turned this off',
        'Use yfph on the computer instead, over Wi-Fi or USB.',
      ),
      HidState.old => ('This needs Android 9 or newer', 'Use yfph on the computer instead.'),
      HidState.bluetoothOff => ('Bluetooth is off', 'Switch it on, then try again.'),
      HidState.denied => (
        'yfph may not use Bluetooth yet',
        'Allow “Nearby devices” for yfph, then try again.',
      ),
      _ => null,
    };
    final can = android && now.state != HidState.byMaker && now.state != HidState.old;
    final used = now.inUse;

    return YfPage(
      title: 'No-install mode',
      actions: const [YfPill('Android only')],
      bottom: YfPrimaryButton(
        label: used == null ? 'Open touchpad' : 'Open touchpad for ${used.name}',
        onTap: used == null ? null : () => unawaited(context.push('/touchpad')),
      ),
      children: [
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: YfSpace.m,
            children: [
              const YfBadge(Ph.bluetooth, size: 56, filled: true),
              Text('Works on any computer or TV', style: YfType.headline.copyWith(color: p.ink)),
              Text(
                'Your phone pairs as a normal Bluetooth keyboard and mouse. Nothing to install on '
                'the other side.',
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
            ],
          ),
        ),
        if (why case (final title, final detail))
          YfCard(
            color: p.warnSoft,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.m,
              children: [
                YfRow(icon: Ph.warning, title: title, detail: detail),
                if (now.state == HidState.denied)
                  const YfQuietButton(
                    label: 'Open settings',
                    icon: Ph.gearSix,
                    onTap: openAppSettings,
                  ),
              ],
            ),
          ),
        if (can)
          YfCard.rows([
            YfSwitchRow(
              icon: Ph.bluetooth,
              title: 'Show up as “yfph keyboard”',
              detail: switch (now.state) {
                HidState.starting => 'Asking your phone…',
                HidState.on when used == null && now.links.isEmpty =>
                  'Now make this phone visible and pair from the other device',
                _ => null,
              },
              value: now.state == HidState.on || now.state == HidState.starting,
              onChanged: now.state == HidState.starting ? null : (v) => unawaited(_switch(v)),
            ),
            if (now.state == HidState.on) ...[
              for (final l in now.links)
                YfRow(
                  icon: l.tv ? Ph.television : Ph.laptop,
                  title: l.name,
                  detail: l.connected
                      ? 'Connected'
                      : _joining == l.address
                      ? 'Connecting…'
                      : 'Paired with this phone',
                  trailing: l.connected
                      ? const YfPill('In use', accent: true)
                      : Icon(Ph.caretRight, size: 18, color: p.inkFaint),
                  onTap: l.connected || _joining != null ? null : () => unawaited(_use(l)),
                ),
              YfRow(
                icon: Ph.plus,
                title: 'Pair another device',
                detail:
                    'Makes this phone visible for 5 minutes. Pick it there in the Bluetooth '
                    'settings.',
                onTap: () => unawaited(_keyboard.visible()),
              ),
            ],
          ]),
        const YfSection('What works this way'),
        YfCard.rows([
          const YfRow(icon: Ph.check, title: 'Touchpad, keyboard, media keys'),
          const YfRow(
            icon: Ph.check,
            title: 'Gamepad and slide clicker',
            detail: 'Depends on the computer',
          ),
          const YfRow(
            icon: Ph.x,
            title: 'Camera, mic, screens, deck',
            detail: 'These need yfph on the computer',
          ),
        ]),
        Text(
          'Some phone makers switch this feature off. yfph checks when you turn it on.',
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
      ],
    );
  }
}

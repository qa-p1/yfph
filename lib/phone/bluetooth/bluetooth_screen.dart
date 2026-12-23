import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/bluetooth_keyboard.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// No-install Bluetooth HID mode screen (`Bluetooth.png`, light & dark, Android only, K2).
class BluetoothScreen extends ConsumerStatefulWidget {
  const BluetoothScreen({super.key, this.oemSupported = true});

  final bool oemSupported;

  @override
  ConsumerState<BluetoothScreen> createState() => _BluetoothScreenState();
}

class _BluetoothScreenState extends ConsumerState<BluetoothScreen> {
  bool _advertising = true;
  String _activeHost = 'Living room TV';

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final isAndroid = state.me.kind == DeviceKind.android;

    return YfPage(
      title: 'No-install mode',
      actions: const [YfPill('Android only')],
      children: [
        // Hero explanation card
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: YfSpace.m,
            children: [
              const YfBadge(Ph.bluetooth, size: 56, filled: true),
              Text('Works on any computer or TV', style: YfType.headline.copyWith(color: p.ink)),
              Text(
                'Your phone pairs as a normal Bluetooth keyboard and mouse. Nothing to install on the other side.',
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
            ],
          ),
        ),

        if (!isAndroid)
          YfCard(
            color: p.warnSoft,
            child: const YfRow(
              icon: Ph.info,
              title: 'Android only',
              detail: 'iPhone and iPad do not allow apps to act as a Bluetooth keyboard.',
            ),
          )
        else if (!widget.oemSupported)
          YfCard(
            color: p.warnSoft,
            child: const YfRow(
              icon: Ph.warning,
              title: BluetoothKeyboard.oemDisabledMessage,
              detail: 'Pair with yfph on your computer over Wi-Fi or USB instead.',
            ),
          )
        else
          YfCard.rows([
            YfSwitchRow(
              icon: Ph.bluetooth,
              title: 'Show up as “yfph keyboard”',
              value: _advertising,
              onChanged: (v) => setState(() => _advertising = v),
            ),
            YfRow(
              icon: Ph.television,
              title: 'Living room TV',
              detail: _activeHost == 'Living room TV' ? 'Connected' : 'Tap to use',
              trailing: _activeHost == 'Living room TV'
                  ? const YfPill('In use', accent: true)
                  : null,
              onTap: () => setState(() => _activeHost = 'Living room TV'),
            ),
            YfRow(
              icon: Ph.laptop,
              title: 'Work laptop',
              detail: _activeHost == 'Work laptop' ? 'Connected' : 'Last used Tuesday',
              trailing: _activeHost == 'Work laptop' ? const YfPill('In use', accent: true) : null,
              onTap: () => setState(() => _activeHost = 'Work laptop'),
            ),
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
          'Some phone makers switch this feature off. yfph checks when you open this page.',
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),

        YfPrimaryButton(
          label: 'Open touchpad',
          onTap: isAndroid && widget.oemSupported ? () => context.push('/touchpad') : null,
        ),
      ],
    );
  }
}

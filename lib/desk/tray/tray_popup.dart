import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/tray/tray_menu.dart';
import 'package:yfph/ui/parts.dart';

/// The small panel at the tray (`Tray.png`): what is live, presets, volume, phones and Stop all.
class TrayPopup extends ConsumerWidget {
  const TrayPopup({super.key, required this.onOpen});

  /// Opens the whole window at a page. Null: where it was.
  final void Function(String? page) onOpen;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;
    final phones = state.devices
        .where((d) => d.kind.isPhone && d.link == LinkStatus.connected)
        .toList();

    Widget job(RoleId role, String on, String off, IconData icon) {
      final phone = trayPhone(state, role);
      final r = phone == null ? null : state.roles[phone.id]?[role];
      final live = isLive(r);
      final muted = live && r?.settings['muted'] == true;
      final more = switch (role) {
        _ when !live => null,
        _ when r?.usedBy != null => 'in ${r!.usedBy}',
        RoleId.camera => '${r?.settings.num0('res', 1080).round()}p',
        _ => null,
      };
      return YfSwitchRow(
        icon: icon,
        title: muted
            ? 'Mic is muted'
            : live
            ? on
            : off,
        detail: phone == null ? 'No phone is connected' : [phone.name, ?more].join(', '),
        value: live,
        onChanged: phone == null
            ? null
            : (v) => tryIt(
                context,
                () => core.run(v ? StartRole(phone.id, role) : StopRole(phone.id, role)),
              ),
      );
    }

    final presets = state.presets.take(4).toList();
    return Scaffold(
      backgroundColor: p.bg,
      body: SafeArea(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(YfSpace.l),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: [
              Row(
                children: [
                  YfPress(
                    onTap: () => onOpen(null),
                    radius: YfRadii.chip,
                    label: 'Open yfph',
                    child: const SizedBox(
                      height: YfSize.minTap,
                      child: Center(child: YfWordmark('yfph')),
                    ),
                  ),
                  const Spacer(),
                  YfIconButton(
                    icon: Ph.gearSix,
                    label: 'Open settings',
                    onTap: () => onOpen('/desk/settings'),
                  ),
                ],
              ),
              YfCard.rows([
                job(RoleId.mic, 'Mic is live', 'Mic is off', Ph.microphone),
                job(webcamRole(state), 'Webcam is on', 'Webcam is off', Ph.videoCamera),
              ]),
              for (var i = 0; i < presets.length; i += 2)
                Row(
                  spacing: YfSpace.s,
                  children: [
                    for (final one in presets.skip(i).take(2))
                      Expanded(
                        child: state.runningPreset == one.id
                            ? YfPrimaryButton(
                                label: one.name,
                                icon: iconByName(one.icon),
                                onTap: () => tryIt(context, () => core.run(const StopPreset())),
                              )
                            : YfQuietButton(
                                label: one.name,
                                icon: iconByName(one.icon),
                                onPage: true,
                                onTap: () => tryIt(context, () => core.run(StartPreset(one.id))),
                              ),
                      ),
                  ],
                ),
              YfCard.rows([
                LiveSlider(
                  label: 'Volume',
                  icon: Ph.speakerHigh,
                  value: (state.computer?.volume ?? 0) * 100,
                  onChanged: (v) => core.run(SetVolume(v / 100)),
                ),
                for (final phone in phones)
                  PhoneLine(
                    phone: phone,
                    onRing: () => tryIt(context, () => core.run(RingDevice(phone.id))),
                  ),
              ]),
              YfQuietButton(
                label: 'Stop all',
                icon: Ph.stop,
                danger: true,
                onTap: () => tryIt(context, () => core.run(const StopAll())),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// A phone with its battery and a bell that rings it.
class PhoneLine extends StatelessWidget {
  const PhoneLine({super.key, required this.phone, required this.onRing});

  final Device phone;
  final VoidCallback onRing;

  @override
  Widget build(BuildContext context) => Row(
    children: [
      Expanded(
        child: YfRow(
          icon: Ph.deviceMobile,
          title: phone.name,
          detail: [if (phone.battery != null) '${phone.battery}%', ?phone.via].join(', '),
        ),
      ),
      YfIconButton(icon: Ph.bellRinging, label: 'Ring ${phone.name}', onTap: onRing),
    ],
  );
}

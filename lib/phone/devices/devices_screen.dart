import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Paired computers, phones and tablets management (`Devices.png`).
class DevicesScreen extends ConsumerStatefulWidget {
  const DevicesScreen({super.key});

  @override
  ConsumerState<DevicesScreen> createState() => _DevicesScreenState();
}

class _DevicesScreenState extends ConsumerState<DevicesScreen> {
  bool _edgeSwitch = true;

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;

    final computers = state.devices.where((d) => d.kind.isComputer).toList();
    final phones = state.devices.where((d) => d.kind.isPhone).toList();
    final activeComputer = computers.where((d) => d.active).firstOrNull ?? computers.firstOrNull;
    final myRoles = state.roles[state.me.id] ?? const <RoleId, RoleStatus>{};

    return YfPage(
      title: 'My devices',
      actions: [
        YfIconButton(
          icon: PhBold.plus,
          label: 'Add a device',
          filled: true,
          onTap: () => context.push('/pair'),
        ),
      ],
      children: [
        const YfSection('Computers'),
        if (computers.isEmpty)
          YfCard(
            child: YfEmpty(
              icon: Ph.monitor,
              title: 'No computers yet',
              detail: 'Pair a Windows, Mac or Linux computer to start.',
              action: YfPrimaryButton(
                label: 'Connect a computer',
                icon: Ph.plug,
                onTap: () => context.push('/pair'),
              ),
            ),
          )
        else
          for (final pc in computers)
            DeviceCard(
              device: pc,
              roles: pc.active ? myRoles : const {},
              onTap: () => _showDeviceActions(context, core, pc),
            ),
        const YfSection('Phones and tablets'),
        DeviceCard(device: state.me, isSelf: true),
        for (final other in phones)
          DeviceCard(
            device: other,
            roles: state.roles[other.id] ?? const {},
            onTap: () => _showDeviceActions(context, core, other),
          ),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.arrowsLeftRight,
            title: 'One keyboard, many computers',
            detail: 'Push the pointer past the edge to switch',
            value: _edgeSwitch,
            onChanged: (v) {
              setState(() => _edgeSwitch = v);
              core.run(SaveSettings({'edge_switch': v}));
            },
          ),
          YfRow(
            icon: Ph.bellRinging,
            title: 'Ring this phone',
            detail: 'From any computer',
            trailing: YfPress(
              onTap: () => core.run(RingDevice(state.me.id)),
              radius: YfRadii.pill,
              label: 'Test ring',
              child: const SizedBox(
                height: YfSize.minTap,
                child: Center(child: YfPill('Test', accent: true)),
              ),
            ),
          ),
        ]),
        if (activeComputer != null)
          YfCard.rows([
            YfRow(
              icon: Ph.shieldCheck,
              title: '${activeComputer.name} can use',
              detail: 'Camera, mic, input',
            ),
            YfRow(
              icon: Ph.prohibit,
              title: "${activeComputer.name} can't use",
              detail: 'Phone screen, notifications',
            ),
          ]),
        if (state.devices.isNotEmpty)
          YfQuietButton(
            label: 'Remove a lost device',
            icon: Ph.trash,
            danger: true,
            onTap: () => _removeLostDevice(context, core, state.devices),
          ),
      ],
    );
  }

  Future<void> _showDeviceActions(BuildContext context, CoreApi core, Device device) async {
    await showYfSheet<void>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text(device.name, style: YfType.heading.copyWith(color: ctx.yf.ink)),
          if (device.kind.isComputer && !device.active)
            YfPrimaryButton(
              label: 'Make this one active',
              icon: Ph.checkCircle,
              onTap: () {
                Navigator.of(ctx).pop();
                core.run(UseDevice(device.id));
              },
            ),
          YfQuietButton(
            label: 'Rename',
            icon: Ph.pencilSimple,
            onTap: () async {
              Navigator.of(ctx).pop();
              await _promptRename(context, core, device);
            },
          ),
          YfQuietButton(
            label: 'Ring',
            icon: Ph.bellRinging,
            onTap: () {
              Navigator.of(ctx).pop();
              core.run(RingDevice(device.id));
            },
          ),
          YfQuietButton(
            label: 'Remove device',
            icon: Ph.trash,
            danger: true,
            onTap: () async {
              Navigator.of(ctx).pop();
              final ok = await ask(
                context,
                title: 'Remove ${device.name}?',
                detail: 'Trust is removed on both sides right away, or next time it appears.',
                yes: 'Remove',
                danger: true,
              );
              if (ok) await core.run(ForgetDevice(device.id));
            },
          ),
        ],
      ),
    );
  }

  Future<void> _promptRename(BuildContext context, CoreApi core, Device device) async {
    final controller = TextEditingController(text: device.name);
    final name = await showYfSheet<String>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.l,
        children: [
          Text('Rename ${device.name}', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          TextField(controller: controller, autofocus: true),
          YfPrimaryButton(
            label: 'Save name',
            onTap: () => Navigator.of(ctx).pop(controller.text.trim()),
          ),
        ],
      ),
    );
    controller.dispose();
    if (name != null && name.isNotEmpty) {
      await core.run(RenameDevice(device.id, name));
    }
  }

  Future<void> _removeLostDevice(BuildContext context, CoreApi core, List<Device> devices) async {
    final picked = await showYfSheet<Device>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Remove a lost device', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          Text(
            'Choose the device to revoke. If it is offline, trust is removed next time it appears.',
            style: YfType.body.copyWith(color: ctx.yf.inkSoft),
          ),
          for (final d in devices)
            YfQuietButton(label: d.name, danger: true, onTap: () => Navigator.of(ctx).pop(d)),
        ],
      ),
    );
    if (picked == null || !context.mounted) return;
    final confirmed = await ask(
      context,
      title: 'Remove ${picked.name}?',
      detail: 'It will no longer be able to connect to your devices.',
      yes: 'Remove device',
      danger: true,
    );
    if (confirmed) {
      await core.run(ForgetDevice(picked.id));
    }
  }
}

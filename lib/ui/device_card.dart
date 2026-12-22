import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/roles.dart';

/// Displays a paired computer, phone, or tablet with its link state, active roles, and status pill.
class DeviceCard extends StatelessWidget {
  const DeviceCard({
    super.key,
    required this.device,
    this.roles = const {},
    this.onTap,
    this.isSelf = false,
    this.trailing,
  });

  final Device device;
  final Map<RoleId, RoleStatus> roles;
  final VoidCallback? onTap;
  final bool isSelf;
  final Widget? trailing;

  @override
  Widget build(BuildContext context) {
    final activeRoles = [
      for (final e in roles.entries)
        if (e.value.run == RoleRun.on || e.value.run == RoleRun.starting)
          roleMetas[e.key]?.title.toLowerCase() ?? e.key.wire,
    ];
    final detail = _detail(activeRoles);
    final pill = _pill();
    return YfCard(
      onTap: onTap,
      child: YfRow(
        icon: _icon(device.kind),
        title: isSelf ? 'This phone' : device.name,
        detail: detail,
        trailing:
            trailing ??
            Row(
              mainAxisSize: MainAxisSize.min,
              spacing: YfSpace.s,
              children: [
                ?pill,
                if (onTap != null) Icon(Ph.caretRight, size: 16, color: context.yf.inkFaint),
              ],
            ),
      ),
    );
  }

  IconData _icon(DeviceKind kind) => switch (kind) {
    DeviceKind.windows => Ph.monitor,
    DeviceKind.macos => Ph.laptop,
    DeviceKind.linux => Ph.desktopTower,
    DeviceKind.android => Ph.deviceMobile,
    DeviceKind.ios => Ph.deviceTablet,
  };

  String _detail(List<String> activeRoles) {
    if (isSelf) {
      final parts = <String>[
        if (device.battery != null) '${device.battery}%',
        device.hot ? 'warm' : 'cool',
      ];
      return parts.join(', ');
    }
    final kindLabel = switch (device.kind) {
      DeviceKind.windows => 'Windows',
      DeviceKind.macos => 'Mac',
      DeviceKind.linux => 'Linux',
      DeviceKind.android => 'Android',
      DeviceKind.ios => 'iOS',
    };
    if (device.active && activeRoles.isNotEmpty) {
      return '$kindLabel, using ${activeRoles.join(' and ')}';
    }
    if (device.link == LinkStatus.connected) {
      final via = device.via ?? 'Wi-Fi';
      return '$kindLabel, on $via';
    }
    if (device.link == LinkStatus.reconnecting) return 'Reconnecting…';
    if (device.kind.isPhone && device.charging) return 'Plugged in';
    if (device.lastSeen != null) return 'Last seen recently';
    return '$kindLabel, offline';
  }

  Widget? _pill() {
    if (isSelf) return const YfPill('You', accent: true);
    if (device.kind.isPhone && device.battery != null) {
      return YfPill('${device.battery}%');
    }
    if (device.active && device.link == LinkStatus.connected) {
      return const YfPill('Now', accent: true);
    }
    if (device.link == LinkStatus.connected) return const YfPill('Ready');
    if (device.link == LinkStatus.reconnecting) return const YfPill('Linking');
    return const YfPill('Asleep');
  }
}

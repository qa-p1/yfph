import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Main phone home screen (`Home.png`).
class HomeScreen extends ConsumerWidget {
  const HomeScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;

    final computers = state.devices.where((d) => d.kind.isComputer).toList();
    final activeComputer = computers.where((d) => d.active).firstOrNull ?? computers.firstOrNull;
    final connected = activeComputer != null && activeComputer.link == LinkStatus.connected;
    final myRoles = state.roles[state.me.id] ?? const <RoleId, RoleStatus>{};
    final visibleRoles = [
      for (final r in homeGridRoles)
        if (state.me.can.isEmpty || state.me.can.contains(r)) r,
    ];

    void openOrPair(String route) {
      if (computers.isEmpty) {
        context.push('/pair');
      } else {
        context.push(route);
      }
    }

    return YfPage(
      children: [
        // Top header bar matching Home.png
        Row(
          spacing: YfSpace.s,
          children: [
            YfWordmark('yfph', size: 22, live: state.anyRoleLive),
            Expanded(
              child: Align(
                alignment: AlignmentDirectional.centerEnd,
                child: YfPress(
                  onTap: () => context.push(computers.isEmpty ? '/pair' : '/devices'),
                  radius: YfRadii.chip,
                  color: p.surface,
                  label: activeComputer != null
                      ? 'Connected to ${activeComputer.name}. Change device'
                      : 'Connect a computer',
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(minHeight: YfSize.minTap),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 12),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        spacing: YfSpace.s,
                        children: [
                          Container(
                            width: 8,
                            height: 8,
                            decoration: BoxDecoration(
                              color: connected ? p.accent : p.inkFaint,
                              shape: BoxShape.circle,
                            ),
                          ),
                          Flexible(
                            child: Text(
                              activeComputer?.name ?? 'Not connected',
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: YfType.strong.copyWith(color: p.ink),
                            ),
                          ),
                          Icon(Ph.caretDown, size: 14, color: p.inkSoft),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
            ),
            YfIconButton(
              icon: Ph.gearSix,
              label: 'Settings',
              onTap: () => context.push('/settings'),
            ),
          ],
        ),
        Text('What should this phone be?', style: YfType.headline.copyWith(color: p.ink)),
        if (state.problem != null)
          FailureCard(failure: state.problem!, onFix: () => context.push('/settings')),
        if (!connected)
          YfCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.m,
              children: [
                YfRow(
                  icon: computers.isEmpty ? Ph.plug : Ph.wifiSlash,
                  title: computers.isEmpty
                      ? 'No computer paired yet'
                      : '${activeComputer!.name} is not connected',
                  detail: computers.isEmpty
                      ? 'Tap any role or connect a computer to begin.'
                      : 'Check that yfph is open on the same Wi-Fi.',
                ),
                YfQuietButton(
                  label: computers.isEmpty ? 'Connect a computer' : 'Reconnect',
                  icon: computers.isEmpty ? Ph.plug : Ph.arrowsClockwise,
                  onTap: () {
                    if (computers.isEmpty) {
                      context.push('/pair');
                    } else {
                      core.run(UseDevice(activeComputer!.id));
                    }
                  },
                ),
              ],
            ),
          ),
        // Horizontal preset strip
        SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          clipBehavior: Clip.none,
          child: Row(
            spacing: YfSpace.cards,
            children: [
              for (final preset in state.presets.take(4))
                PresetTile(
                  preset: preset,
                  running: state.runningPreset == preset.id,
                  onTap: () async {
                    if (computers.isEmpty) {
                      context.push('/pair');
                      return;
                    }
                    await core.run(StartPreset(preset.id));
                    if (!context.mounted) return;
                    if (preset.id == 'meeting') {
                      context.push('/meeting');
                    } else if (preset.id == 'gaming') {
                      context.push('/gamepad');
                    } else if (preset.id == 'presenting') {
                      context.push('/slides');
                    } else if (preset.id == 'couch') {
                      context.push('/remote');
                    }
                  },
                  onLongPress: () => context.push('/presets/${preset.id}'),
                ),
              SizedBox(
                width: 136,
                child: YfTile(
                  label: 'More',
                  detail: 'All presets',
                  icon: Ph.plus,
                  color: p.surface,
                  onColor: p.ink,
                  onTap: () => context.push('/presets'),
                ),
              ),
            ],
          ),
        ),
        // Role grid (2 columns, intrinsic height so 1.6x text scale never overflows)
        Column(
          spacing: YfSpace.cards,
          children: [
            for (var i = 0; i < visibleRoles.length; i += 2)
              IntrinsicHeight(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.cards,
                  children: [
                    Expanded(
                      child: RoleCard(
                        role: visibleRoles[i],
                        status: myRoles[visibleRoles[i]],
                        disabled: !connected,
                        onTap: () => openOrPair(roleMetas[visibleRoles[i]]!.route),
                      ),
                    ),
                    Expanded(
                      child: i + 1 < visibleRoles.length
                          ? RoleCard(
                              role: visibleRoles[i + 1],
                              status: myRoles[visibleRoles[i + 1]],
                              disabled: !connected,
                              onTap: () => openOrPair(roleMetas[visibleRoles[i + 1]]!.route),
                            )
                          : const SizedBox.shrink(),
                    ),
                  ],
                ),
              ),
          ],
        ),
        YfQuietButton(
          label: 'Everything it can be',
          icon: Ph.sparkle,
          onPage: true,
          onTap: () => context.push('/roles'),
        ),
        if (state.anyRoleLive)
          YfQuietButton(
            label: 'Stop all',
            icon: Ph.stop,
            danger: true,
            onTap: () => core.run(const StopAll()),
          ),
      ],
    );
  }
}

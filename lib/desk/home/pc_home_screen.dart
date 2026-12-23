import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Computer home dashboard (`PCHome.png`): connected phones/tablets, live usage, setup alerts, presets.
class PcHomeScreen extends ConsumerWidget {
  const PcHomeScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;

    final phones = state.devices.where((d) => d.kind.isPhone).toList();
    final neededSetup = state.setup.where((s) => s.state != SetupState.ok).toList();

    return YfPage(
      title: 'Your desk',
      back: false,
      maxWidth: 1120,
      actions: [
        if (state.anyRoleLive)
          InlineButton(
            label: 'Stop all',
            icon: Ph.stop,
            danger: true,
            onTap: () => core.run(const StopAll()),
          ),
      ],
      children: [
        if (state.problem != null)
          FailureCard(failure: state.problem!, onFix: () => core.run(const ShowPairing())),
        for (final item in neededSetup)
          YfCard(
            child: YfRow(
              icon: Ph.wrench,
              title: item.title,
              detail: item.why,
              trailing: InlineButton(
                label: 'Set up',
                primary: true,
                onTap: () => core.run(RunSetup(item.id)),
              ),
            ),
          ),
        if (phones.isEmpty)
          YfEmpty(
            icon: Ph.deviceMobile,
            title: 'No phone paired yet',
            detail:
                'Pair a phone or tablet to turn it into a webcam, mic, touchpad, or second screen.',
            action: YfPrimaryButton(
              label: 'Pair a phone',
              icon: Ph.qrCode,
              onTap: () => context.go('/desk/pair'),
            ),
          )
        else
          LayoutBuilder(
            builder: (context, constraints) {
              final twoCol = constraints.maxWidth >= 680;
              final cards = <Widget>[
                for (final phone in phones)
                  _DeskPhoneCard(
                    phone: phone,
                    roles: state.roles[phone.id] ?? const {},
                    onGiveJob: () => _pickJob(context, core, phone),
                  ),
                _InUseRightNowCard(state: state),
              ];
              if (!twoCol) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.cards,
                  children: cards,
                );
              }
              return Column(
                spacing: YfSpace.cards,
                children: [
                  for (var i = 0; i < cards.length; i += 2)
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: YfSpace.cards,
                      children: [
                        Expanded(child: cards[i]),
                        Expanded(
                          child: i + 1 < cards.length ? cards[i + 1] : const SizedBox.shrink(),
                        ),
                      ],
                    ),
                ],
              );
            },
          ),
        const YfSection('Presets'),
        SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: Row(
            spacing: YfSpace.cards,
            children: [
              for (final preset in state.presets)
                SizedBox(
                  width: 148,
                  child: PresetTile(
                    preset: preset,
                    running: state.runningPreset == preset.id,
                    onTap: () => core.run(StartPreset(preset.id)),
                  ),
                ),
              YfPress(
                onTap: () => context.go('/desk/deck'),
                radius: YfRadii.card,
                color: p.surface,
                label: 'New preset',
                child: SizedBox(
                  width: 120,
                  height: 112,
                  child: Padding(
                    padding: const EdgeInsets.all(YfSpace.l),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      children: [
                        Icon(Ph.plus, size: 22, color: p.ink),
                        Text('New', style: YfType.title.copyWith(color: p.ink)),
                      ],
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Future<void> _pickJob(BuildContext context, CoreApi core, Device phone) async {
    const jobs = [
      (RoleId.camera, 'Webcam', Ph.videoCamera),
      (RoleId.mic, 'Mic', Ph.microphone),
      (RoleId.touchpad, 'Touchpad', Ph.handSwipeRight),
      (RoleId.screen, 'Second screen', Ph.monitor),
      (RoleId.draw, 'Drawing tablet', Ph.penNib),
      (RoleId.scan, 'Document camera', Ph.fileText),
    ];
    await showYfSheet<void>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Give ${phone.name} a job', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          for (final j in jobs)
            YfRow(
              icon: j.$3,
              title: j.$2,
              onTap: () {
                Navigator.of(ctx).pop();
                core.run(StartRole(phone.id, j.$1));
              },
            ),
        ],
      ),
    );
  }
}

class _DeskPhoneCard extends StatelessWidget {
  const _DeskPhoneCard({required this.phone, required this.roles, required this.onGiveJob});

  final Device phone;
  final Map<RoleId, RoleStatus> roles;
  final VoidCallback onGiveJob;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final activeRoles = roles.entries
        .where((e) => e.value.run == RoleRun.on || e.value.run == RoleRun.starting)
        .map((e) => e.key)
        .toList();
    final isLive = activeRoles.isNotEmpty;
    final statusLine = [
      if (phone.pingMs != null && phone.via != null)
        '${phone.pingMs} ms over ${phone.via}'
      else if (phone.link == LinkStatus.connected)
        'Ready'
      else
        'Asleep',
      if (phone.battery != null)
        phone.charging ? '${phone.battery}% and charging' : '${phone.battery}%',
    ].join(', ');

    final inner = Row(
      crossAxisAlignment: CrossAxisAlignment.center,
      spacing: YfSpace.l,
      children: [
        // Miniature device frame preview
        Container(
          width: 72,
          height: 124,
          decoration: BoxDecoration(
            color: YfSwatch.night.color,
            borderRadius: BorderRadius.circular(YfRadii.card),
            border: Border.all(color: p.ink, width: 3),
          ),
          alignment: Alignment.center,
          child: Icon(
            activeRoles.contains(RoleId.camera)
                ? Ph.userCircle
                : activeRoles.contains(RoleId.scan)
                ? Ph.fileText
                : Ph.deviceMobile,
            size: 32,
            color: YfSwatch.night.on,
          ),
        ),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            spacing: YfSpace.s,
            children: [
              Text(phone.name, style: YfType.title.copyWith(color: p.ink)),
              Text(statusLine, style: YfType.caption.copyWith(color: p.inkSoft)),
              if (activeRoles.isNotEmpty)
                Wrap(
                  spacing: YfSpace.xs,
                  runSpacing: YfSpace.xs,
                  children: [
                    for (final r in activeRoles.take(3))
                      YfPill(roleMetas[r]?.title ?? r.wire, accent: true),
                  ],
                ),
              YfQuietButton(label: 'Give it a job', icon: Ph.plus, onTap: onGiveJob),
            ],
          ),
        ),
      ],
    );

    final box = ConstrainedBox(
      constraints: const BoxConstraints(minHeight: 168),
      child: Padding(padding: const EdgeInsets.all(YfSpace.l), child: inner),
    );
    return isLive
        ? YfCard(
            padding: EdgeInsets.zero,
            child: YfTide(fraction: 0.62, child: box),
          )
        : YfCard(padding: EdgeInsets.zero, child: box);
  }
}

class _InUseRightNowCard extends StatelessWidget {
  const _InUseRightNowCard({required this.state});

  final CoreState state;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final liveEntries = <(RoleId, RoleStatus)>[];
    for (final devRoles in state.roles.values) {
      for (final e in devRoles.entries) {
        if (e.value.run == RoleRun.on) {
          liveEntries.add((e.key, e.value));
        }
      }
    }
    final camName = state.me.kind == DeviceKind.macos ? 'OBS Virtual Camera' : 'yfph Camera';

    return YfCard(
      padding: const EdgeInsets.all(YfSpace.l),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: YfSpace.m,
        children: [
          Text('In use right now', style: YfType.title.copyWith(color: p.ink)),
          if (liveEntries.isEmpty)
            const YfRow(
              icon: Ph.shieldCheck,
              title: 'Nothing is watching or listening',
              detail: 'Turn on a role whenever you need it',
            )
          else ...[
            for (final item in liveEntries.take(2))
              YfRow(
                icon: item.$1 == RoleId.camera ? Ph.videoCamera : Ph.microphone,
                title: item.$1 == RoleId.camera
                    ? '${item.$2.usedBy ?? 'An app'} is using $camName'
                    : '${item.$2.usedBy ?? 'An app'} is using yfph Mic',
                detail: item.$1 == RoleId.camera
                    ? '${(item.$2.settings['res'] as num?)?.toInt() ?? 1080}p, '
                          '${(item.$2.settings['fps'] as num?)?.toInt() ?? 30} fps'
                    : (item.$2.settings['denoise'] == true ? 'Noise removed' : 'Live audio'),
                trailing: const YfLive('Live'),
              ),
            const YfRow(icon: Ph.shieldCheck, title: 'Nothing else is watching or listening'),
          ],
        ],
      ),
    );
  }
}

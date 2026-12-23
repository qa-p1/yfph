import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Microphone control screen (`Mic.png`, always dark).
class MicScreen extends ConsumerWidget {
  const MicScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final status = state.roles[state.me.id]?[RoleId.mic];
    final settings = status?.settings ?? const <String, Object?>{};

    final muted = settings['muted'] as bool? ?? false;
    final mode = settings['mode'] as String? ?? 'always';
    final denoise = settings['denoise'] as bool? ?? true;
    final echo = settings['echo'] as bool? ?? true;
    final steady = settings['steady'] as bool? ?? true;
    final monitor = settings['monitor'] as bool? ?? false;
    final bass = (((settings['bass'] as num?)?.toDouble() ?? 0.16) + 1) * 50;
    final voice = (((settings['voice'] as num?)?.toDouble() ?? 0.28) + 1) * 50;
    final bright = (((settings['bright'] as num?)?.toDouble() ?? -0.06) + 1) * 50;
    final guestPhone = state.devices.where((d) => d.kind.isPhone).firstOrNull;

    void update(Map<String, Object?> patch) {
      if (status == null || status.run == RoleRun.off) {
        core.run(StartRole(state.me.id, RoleId.mic, patch));
      } else {
        core.run(ChangeRole(state.me.id, RoleId.mic, patch));
      }
    }

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: 'Mic',
            actions: [
              if (status?.usedBy != null)
                YfLive('In ${status!.usedBy}')
              else if (status?.run == RoleRun.on && !muted)
                const YfLive('Live'),
            ],
            children: [
              if (status?.problem != null)
                FailureCard(
                  failure: status!.problem!,
                  onFix: () => core.run(const RunSetup('mic')),
                ),
              MuteButton(
                muted: muted,
                enabled: true,
                pushToTalk: mode == 'ptt',
                onTap: () => update({'muted': !muted}),
                onHoldStart: () => update({'muted': false}),
                onHoldEnd: () => update({'muted': true}),
              ),
              StreamBuilder<List<double>>(
                stream: core.levels(RoleId.mic),
                builder: (context, snap) {
                  final levels = muted
                      ? List<double>.filled(24, 0.05)
                      : (snap.data ?? List<double>.filled(24, 0.3));
                  return YfCard(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: YfSpace.m,
                      children: [
                        YfMeter(levels: levels, height: 52),
                        Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          spacing: YfSpace.s,
                          children: [
                            Flexible(
                              child: Text(
                                muted ? 'Muted' : 'Level is good',
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: YfType.strong.copyWith(color: p.ink),
                              ),
                            ),
                            Text(
                              '${state.me.pingMs ?? 18} ms delay',
                              style: YfType.numberSmall.copyWith(color: p.inkSoft),
                            ),
                          ],
                        ),
                      ],
                    ),
                  );
                },
              ),
              YfSegmented<String>(
                values: const ['always', 'ptt', 'gate'],
                labels: const ['Always on', 'Push to talk', 'When I speak'],
                value: mode,
                onChanged: (m) => update({'mode': m, if (m == 'ptt') 'muted': true}),
              ),
              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.speakerSimpleSlash,
                  title: 'Remove noise',
                  detail: 'Fans, typing, traffic',
                  value: denoise,
                  onChanged: (v) => update({'denoise': v}),
                ),
                YfSwitchRow(
                  icon: Ph.arrowsInLineHorizontal,
                  title: 'Remove echo',
                  value: echo,
                  onChanged: (v) => update({'echo': v}),
                ),
                YfSwitchRow(
                  icon: Ph.waves,
                  title: 'Steady my volume',
                  value: steady,
                  onChanged: (v) => update({'steady': v}),
                ),
                YfSwitchRow(
                  icon: Ph.ear,
                  title: 'Hear myself',
                  value: monitor,
                  onChanged: (v) => update({'monitor': v}),
                ),
              ]),
              YfCard.rows([
                Text('Tone', style: YfType.title.copyWith(color: p.ink)),
                YfSliderRow(
                  label: 'Bass',
                  value: bass.clamp(0, 100),
                  onChanged: (v) => update({'bass': (v / 50) - 1}),
                ),
                YfSliderRow(
                  label: 'Voice',
                  value: voice.clamp(0, 100),
                  onChanged: (v) => update({'voice': (v / 50) - 1}),
                ),
                YfSliderRow(
                  label: 'Bright',
                  value: bright.clamp(0, 100),
                  onChanged: (v) => update({'bright': (v / 50) - 1}),
                ),
              ]),
              LayoutBuilder(
                builder: (context, c) {
                  final stack = c.maxWidth < 310 || MediaQuery.textScalerOf(context).scale(14) > 18;
                  final voiceBtn = YfQuietButton(
                    label: 'Voice changer',
                    icon: Ph.maskHappy,
                    onPage: true,
                    onTap: () => context.push('/voice'),
                  );
                  final boardBtn = YfQuietButton(
                    label: 'Soundboard',
                    icon: Ph.musicNotes,
                    onPage: true,
                    onTap: () => context.push('/soundboard'),
                  );
                  if (stack) {
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: YfSpace.cards,
                      children: [voiceBtn, boardBtn],
                    );
                  }
                  return Row(
                    spacing: YfSpace.cards,
                    children: [
                      Expanded(child: voiceBtn),
                      Expanded(child: boardBtn),
                    ],
                  );
                },
              ),
              if (guestPhone != null)
                YfCard(
                  onTap: () => core.run(StartRole(guestPhone.id, RoleId.mic)),
                  child: YfRow(
                    icon: Ph.users,
                    title: 'Second mic',
                    detail: '${guestPhone.name}, as guest mic',
                    trailing: const YfPill('Ready', accent: true),
                  ),
                ),
            ],
          );
        },
      ),
    );
  }
}

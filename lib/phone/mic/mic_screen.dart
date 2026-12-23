import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// The phone as a microphone (`Mic.png`, always dark).
class MicScreen extends ConsumerWidget {
  const MicScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = ref.live;
    final now = ref.myRole(RoleId.mic);
    final set = ref.roleSettings(RoleId.mic);
    final on = const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(now.run);
    final mode = set.str('mode', 'always');
    final muted = set.yes('muted', or: mode == 'ptt');
    final pc = s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final others = s.devices.where(
      (d) => d.kind.isPhone && d.id != s.me.id && d.link == LinkStatus.connected,
    );
    void change(Map<String, Object?> patch) => ref.setRole(RoleId.mic, patch);

    Widget tone(String label, String key) => LiveSlider(
      label: label,
      value: (set.num0(key) + 1) * 50,
      onMoving: (v) => change({key: v / 50 - 1}),
      onChanged: (v) => change({key: v / 50 - 1}),
    );

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        return YfPage(
          title: 'Mic',
          actions: [
            if (on && now.usedBy != null)
              YfLive('In ${now.usedBy}')
            else if (on && !muted)
              const YfLive('Live'),
          ],
          children: [
            if (now.problem != null)
              FailureCard(
                failure: now.problem!,
                onFix: () => now.problem!.code == FailureCode.needsSetup
                    ? unawaited(
                        tryIt(context, () => ref.read(coreProvider).tell('setup', {'id': 'mic'})),
                      )
                    : unawaited(ref.startRole(context, RoleId.mic)),
              ),
            if (!on)
              YfPrimaryButton(
                label: 'Turn the mic on',
                trailing: pc?.name,
                icon: Ph.microphone,
                onTap: () => unawaited(ref.startRole(context, RoleId.mic)),
              )
            else
              MuteButton(
                muted: muted,
                enabled: true,
                pushToTalk: mode == 'ptt',
                onTap: () => change({'muted': !muted}),
                onHoldStart: () => change({'muted': false}),
                onHoldEnd: () => change({'muted': true}),
              ),
            LevelBars(
              role: RoleId.mic,
              silent: !on || muted,
              height: 52,
              builder: (context, bars, loud) => YfCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.m,
                  children: [
                    bars,
                    Row(
                      spacing: YfSpace.s,
                      children: [
                        Expanded(
                          child: Text(
                            _level(on: on, muted: muted, loud: loud),
                            style: YfType.strong.copyWith(color: p.ink),
                          ),
                        ),
                        if (pc?.pingMs case final int ms)
                          Text(
                            '$ms ms delay',
                            style: YfType.numberSmall.copyWith(color: p.inkSoft),
                          ),
                      ],
                    ),
                  ],
                ),
              ),
            ),
            YfSegmented<String>(
              values: const ['always', 'ptt', 'speak'],
              labels: const ['Always on', 'Push to talk', 'When I speak'],
              value: mode,
              onChanged: (m) => change({'mode': m, 'muted': m == 'ptt'}),
            ),
            YfCard.rows([
              YfSwitchRow(
                icon: Ph.speakerSimpleSlash,
                title: 'Remove noise',
                detail: 'Fans, typing, traffic',
                value: set.yes('denoise', or: true),
                onChanged: (v) => change({'denoise': v}),
              ),
              YfSwitchRow(
                icon: Ph.arrowsInLineHorizontal,
                title: 'Remove echo',
                value: set.yes('echo', or: true),
                onChanged: (v) => change({'echo': v}),
              ),
              YfSwitchRow(
                icon: Ph.waves,
                title: 'Steady my volume',
                value: set.yes('steady', or: true),
                onChanged: (v) => change({'steady': v}),
              ),
              ValueListenableBuilder(
                valueListenable: PhoneSystem.instance.headphones,
                builder: (context, headphones, _) => YfSwitchRow(
                  icon: Ph.ear,
                  title: 'Hear myself',
                  // Over the speaker it would howl, so it waits for headphones.
                  detail: set.yes('monitor') && !headphones ? 'Put on headphones to hear it' : null,
                  value: set.yes('monitor'),
                  onChanged: (v) => change({'monitor': v}),
                ),
              ),
            ]),
            YfCard.rows([
              Text('Tone', style: YfType.title.copyWith(color: p.ink)),
              tone('Bass', 'bass'),
              tone('Voice', 'voice'),
              tone('Bright', 'bright'),
            ]),
            PairRow([
              YfQuietButton(
                label: 'Voice changer',
                icon: Ph.maskHappy,
                onPage: true,
                onTap: () => context.push('/voice'),
              ),
              YfQuietButton(
                label: 'Soundboard',
                icon: Ph.musicNotes,
                onPage: true,
                onTap: () => context.push('/soundboard'),
              ),
            ]),
            for (final d in others.take(3))
              _SecondMic(device: d, status: s.roles[d.id]?[RoleId.mic]),
            if (on)
              YfQuietButton(
                label: 'Turn off',
                icon: Ph.power,
                danger: true,
                onTap: () => ref.stopRole(RoleId.mic),
              ),
          ],
        );
      },
    );
  }

  static String _level({required bool on, required bool muted, required double loud}) {
    if (!on) return 'The mic is off';
    if (muted) return 'Muted';
    if (loud > 0.94) return 'Too loud, hold it further away';
    if (loud > 0.12) return 'Level is good';
    return 'Say something';
  }
}

/// Another phone as a mic for a guest, mixed into the same microphone.
class _SecondMic extends ConsumerWidget {
  const _SecondMic({required this.device, required this.status});

  final Device device;
  final RoleStatus? status;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final on = status?.run == RoleRun.on;
    return YfCard(
      onTap: () => unawaited(
        tryIt(
          context,
          () => core.run(
            on ? StopRole(device.id, RoleId.mic) : StartRole(device.id, RoleId.mic, const {}),
          ),
        ),
      ),
      child: YfRow(
        icon: Ph.users,
        title: 'Second mic',
        detail: '${device.name}, as guest mic',
        trailing: YfPill(on ? 'On' : 'Ready', accent: true),
      ),
    );
  }
}

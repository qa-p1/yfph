import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/sound_player.dart';
import 'package:yfph/ui/parts.dart';

/// The computer's sound on the phone, phones as speakers, the phone's sound on the computer, and
/// the mixer (`Sound.png`).
class SoundScreen extends ConsumerStatefulWidget {
  const SoundScreen({super.key});

  @override
  ConsumerState<SoundScreen> createState() => _SoundScreenState();
}

enum _Tab {
  here('PC to phone'),
  speakers('Speakers'),
  toPc('Phone to PC');

  const _Tab(this.label);
  final String label;
}

class _SoundScreenState extends ConsumerState<SoundScreen> {
  _Tab? _chosen;

  @override
  Widget build(BuildContext context) {
    final s = ref.live;
    final phoneOut = ref.myRole(RoleId.phoneSound).run == RoleRun.on;
    // Only Android lets an app take the sound of other apps.
    final tabs = [_Tab.here, _Tab.speakers, if (s.me.kind != DeviceKind.ios) _Tab.toPc];
    final tab = _chosen ?? (phoneOut ? _Tab.toPc : _Tab.here);
    final pc = s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final pcName = pc?.name ?? 'your computer';

    return YfPage(
      title: 'Sound',
      children: [
        YfSegmented<_Tab>(
          values: tabs,
          labels: [for (final t in tabs) t.label],
          value: tab,
          onChanged: (t) => setState(() => _chosen = t),
        ),
        switch (tab) {
          _Tab.here => const _SoundCard(
            role: RoleId.pcSound,
            icon: Ph.headphones,
            off: 'Hear your PC here',
            offDetail: 'Films, games and calls, on your headphones',
            on: 'PC sound plays here',
          ),
          _Tab.speakers => const _Speakers(),
          _Tab.toPc => const _SoundCard(
            role: RoleId.phoneSound,
            icon: Ph.speakerHifi,
            off: 'Play phone sound on your PC',
            offDetail: 'Some apps, like films, do not allow it',
            on: 'Phone sound plays on your PC',
          ),
        },
        if (tab == _Tab.here) ...[
          YfCard.rows([
            YfSwitchRow(
              icon: Ph.speakerSlash,
              title: 'PC stays silent',
              detail: 'Only you hear it',
              value: ref.roleSettings(RoleId.pcSound).yes('mute_pc', or: true),
              onChanged: (v) => ref.setRole(RoleId.pcSound, {'mute_pc': v}),
            ),
          ]),
          const _EchoHint(),
        ],
        MixerCard(name: pcName),
        PlayingCard(name: pcName),
      ],
    );
  }
}

class _SoundCard extends ConsumerWidget {
  const _SoundCard({
    required this.role,
    required this.icon,
    required this.off,
    required this.offDetail,
    required this.on,
  });

  final RoleId role;
  final IconData icon;
  final String off;
  final String offDetail;
  final String on;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final now = ref.myRole(role);
    final live = const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(now.run);
    final silent = ref.roleSettings(role).yes('mute_pc', or: true);
    if (now.problem != null && !live) {
      return FailureCard(
        failure: now.problem!,
        onFix: () => unawaited(ref.startRole(context, role)),
      );
    }
    return YfCard(
      progress: live ? 0.72 : null,
      active: live,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Row(
            spacing: YfSpace.m,
            children: [
              YfBadge(icon, filled: live, size: 48),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(live ? on : off, style: YfType.title.copyWith(color: p.ink)),
                    ValueListenableBuilder(
                      valueListenable: PhoneSystem.instance.headphones,
                      builder: (context, head, _) => Text(
                        !live
                            ? offDetail
                            : role == RoleId.pcSound
                            ? '${head ? 'Headphones on' : 'On the speaker'}, '
                                  '${silent ? 'PC stays silent' : 'PC plays too'}'
                            : 'Apps that do not allow it stay silent',
                        style: YfType.caption.copyWith(color: p.inkSoft),
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
          if (live && role == RoleId.pcSound) LevelBars(role: role, height: 42),
          if (live)
            YfQuietButton(
              label: 'Stop',
              icon: Ph.stop,
              onPage: true,
              onTap: () => ref.stopRole(role),
            )
          else
            YfPrimaryButton(
              label: 'Start',
              icon: Ph.play,
              onTap: () => unawaited(
                ref.startRole(context, role, {
                  if (role == RoleId.pcSound) ...const {'together': false, 'place': 'all'},
                }),
              ),
            ),
        ],
      ),
    );
  }
}

/// Mic and phone speaker at once send the computer's sound back into the call.
class _EchoHint extends ConsumerWidget {
  const _EchoHint();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final mic = ref.myRole(RoleId.mic).run == RoleRun.on;
    final sound = ref.myRole(RoleId.pcSound).run == RoleRun.on;
    return ValueListenableBuilder(
      valueListenable: PhoneSystem.instance.headphones,
      builder: (context, head, _) =>
          SoundPlayer.needsHeadphonesWarning(
            micOn: mic,
            pcSoundOn: sound,
            headphonesConnected: head,
          )
          ? YfCard(
              color: context.yf.warnSoft,
              child: const YfRow(
                icon: Ph.headphones,
                title: 'Use headphones to stop echo',
                detail: 'Your mic and phone speaker are both on.',
              ),
            )
          : const SizedBox.shrink(),
    );
  }
}

/// Several phones play as one: left, right and back.
class _Speakers extends ConsumerStatefulWidget {
  const _Speakers();

  @override
  ConsumerState<_Speakers> createState() => _SpeakersState();
}

class _SpeakersState extends ConsumerState<_Speakers> {
  bool _listening = false;

  Future<void> _lineUp() async {
    final core = ref.read(coreProvider);
    final me = core.now.me.id;
    setState(() => _listening = true);
    final micWasOn = core.now.roles[me]?[RoleId.mic]?.run == RoleRun.on;
    await tryIt(context, () async {
      // Echo removal would take the tones away that it has to hear.
      final echo = core.now.roles[me]?[RoleId.mic]?.settings['echo'] ?? true;
      if (micWasOn) {
        await core.run(ChangeRole(me, RoleId.mic, const {'echo': false}));
      } else {
        await core.run(StartRole(me, RoleId.mic, const {'echo': false, 'muted': false}));
      }
      try {
        await Future<void>.delayed(const Duration(milliseconds: 900));
        final got = await core.ask('speakers.align', const {}, '', const Duration(seconds: 40));
        if (mounted) say(context, '${got['phones']} phones play together now');
      } finally {
        await core.run(
          micWasOn ? ChangeRole(me, RoleId.mic, {'echo': echo}) : StopRole(me, RoleId.mic),
        );
      }
    });
    if (mounted) setState(() => _listening = false);
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final s = ref.live;
    final core = ref.watch(coreProvider);
    final phones = [
      s.me,
      ...s.devices.where((d) => d.kind.isPhone && d.link == LinkStatus.connected),
    ];
    var on = 0;
    final rows = <Widget>[];
    for (final (i, d) in phones.indexed) {
      final role = s.roles[d.id]?[RoleId.pcSound];
      final live = role?.run == RoleRun.on || role?.run == RoleRun.starting;
      if (live) on++;
      rows
        ..add(
          YfSwitchRow(
            icon: Ph.speakerHifi,
            title: d.id == s.me.id ? 'This phone' : d.name,
            value: live,
            onChanged: (v) => unawaited(
              tryIt(context, () async {
                if (!v) return core.run(StopRole(d.id, RoleId.pcSound));
                await core.run(
                  StartRole(d.id, RoleId.pcSound, {
                    'mute_pc': true,
                    'together': true,
                    'place': phones.length == 1 ? 'all' : (i.isEven ? 'left' : 'right'),
                  }),
                );
                // A phone that played alone until now joins the others.
                for (final o in phones) {
                  final r = s.roles[o.id]?[RoleId.pcSound];
                  if (o.id == d.id || r?.run != RoleRun.on) continue;
                  if (r!.settings['together'] == true) continue;
                  await core.run(ChangeRole(o.id, RoleId.pcSound, const {'together': true}));
                }
              }),
            ),
          ),
        )
        ..addAll([
          if (live)
            YfChips<String>(
              inCard: true,
              value: (role?.settings ?? const {}).str('place', 'all'),
              choices: const [
                YfChoice('all', 'All'),
                YfChoice('left', 'Left'),
                YfChoice('right', 'Right'),
                YfChoice('back', 'Back'),
              ],
              onChanged: (v) => unawaited(
                tryIt(context, () => core.run(ChangeRole(d.id, RoleId.pcSound, {'place': v}))),
              ),
            ),
        ]);
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.blocks,
      children: [
        YfCard.rows(rows),
        if (phones.length == 1)
          Text(
            'Pair another phone or tablet with the computer to play in two places at once.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        if (on > 1) ...[
          YfPrimaryButton(
            label: _listening ? 'Listening…' : 'Line them up',
            icon: Ph.ear,
            busy: _listening,
            onTap: _listening ? null : () => unawaited(_lineUp()),
          ),
          Text(
            'Hold this phone between the others. Each one plays a short tone, and yfph makes '
            'them play at the same moment.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        ],
      ],
    );
  }
}

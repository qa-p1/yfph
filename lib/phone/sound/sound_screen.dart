import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/sound_player.dart';
import 'package:yfph/ui/parts.dart';

/// Sound screen (`Sound.png`, light & dark, A3/A4):
/// PC to phone / Speakers / Phone to PC (hidden on iOS), acoustic-loop headphones prompt,
/// live per-app Mixer sliders, Play through & Mute PC mic, and media playback card.
class SoundScreen extends ConsumerStatefulWidget {
  const SoundScreen({super.key, this.headphonesConnected = false});

  final bool headphonesConnected;

  @override
  ConsumerState<SoundScreen> createState() => _SoundScreenState();
}

class _SoundScreenState extends ConsumerState<SoundScreen> {
  int _tab = 0; // 0 = PC to phone, 1 = Speakers, 2 = Phone to PC
  bool _pcMuted = false;
  bool _playingMedia = true;
  final Map<String, double> _appVols = {'Game': 80, 'Discord': 55, 'Spotify': 30, 'Chrome': 45};

  void _notice(String text) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final isIos = state.me.kind == DeviceKind.ios;
    final pcName =
        state.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.name ??
        state.devices.where((d) => d.kind.isComputer).firstOrNull?.name ??
        'Desk PC';
    final pcVol = (state.computer?.volume ?? 0.64) * 100;
    final micOn = state.roles[state.me.id]?[RoleId.mic]?.run == RoleRun.on;
    final pcSoundOn = state.roles[state.me.id]?[RoleId.pcSound]?.run == RoleRun.on || _tab == 0;
    final offerHeadphones = SoundPlayer.needsHeadphonesWarning(
      micOn: micOn,
      pcSoundOn: pcSoundOn,
      headphonesConnected: widget.headphonesConnected,
    );

    final tabs = isIos
        ? const ['PC to phone', 'Speakers']
        : const ['PC to phone', 'Speakers', 'Phone to PC'];
    final safeTab = _tab.clamp(0, tabs.length - 1);

    return YfPage(
      title: 'Sound',
      children: [
        YfSegmented<int>(
          values: [for (var i = 0; i < tabs.length; i++) i],
          labels: tabs,
          value: safeTab,
          onChanged: (i) {
            setState(() => _tab = i);
            if (i == 0) {
              core.run(StartRole(state.me.id, RoleId.pcSound, const {'mute_pc': true}));
            } else if (i == 2 && !isIos) {
              core.run(StartRole(state.me.id, RoleId.phoneSound));
            }
          },
        ),

        // Hero card with YfTide + waveform
        YfCard(
          progress: safeTab == 0 ? 0.68 : 0.38,
          active: pcSoundOn,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: [
              Row(
                spacing: YfSpace.m,
                children: [
                  const YfBadge(Ph.headphones, filled: true, size: 48),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(switch (safeTab) {
                          0 => 'PC sound plays here',
                          1 => 'Phone speakers active',
                          _ => 'Phone sound goes to PC',
                        }, style: YfType.title.copyWith(color: p.ink)),
                        Text(switch (safeTab) {
                          0 => 'Headphones on, PC stays silent',
                          1 => 'Using paired phones in sync',
                          _ => 'Apps that block capture stay silent',
                        }, style: YfType.caption.copyWith(color: p.inkSoft)),
                      ],
                    ),
                  ),
                ],
              ),
              StreamBuilder<List<double>>(
                stream: core.levels(RoleId.pcSound),
                builder: (context, snap) {
                  final bars = snap.data ?? List<double>.filled(24, 0.45);
                  return YfMeter(levels: bars, height: 42);
                },
              ),
            ],
          ),
        ),

        if (offerHeadphones)
          YfCard(
            color: p.warnSoft,
            child: const YfRow(
              icon: Ph.headphones,
              title: 'Use headphones to stop echo',
              detail: 'Your mic and phone speaker are both on.',
            ),
          ),

        YfSection('Mixer', note: pcName),
        YfCard.rows([
          YfSliderRow(
            icon: Ph.speakerHigh,
            label: 'Everything',
            labelWidth: 82,
            value: pcVol.clamp(0, 100),
            onChanged: (v) => core.run(SetVolume(v / 100)),
          ),
          for (final entry in _appVols.entries)
            YfSliderRow(
              icon: switch (entry.key) {
                'Game' => Ph.gameController,
                'Discord' => Ph.chats,
                'Spotify' => Ph.musicNotes,
                _ => Ph.browser,
              },
              label: entry.key,
              labelWidth: 82,
              value: entry.value,
              onChanged: (v) => setState(() => _appVols[entry.key] = v),
            ),
        ]),

        YfCard.rows([
          YfRow(
            icon: Ph.headphones,
            title: 'Play through',
            detail: 'Speakers on $pcName',
            trailing: InlineButton(label: 'Change', onTap: () => _notice('Output device switched')),
          ),
          YfSwitchRow(
            icon: Ph.microphoneSlash,
            title: 'Mute $pcName mic',
            value: _pcMuted,
            onChanged: (v) {
              setState(() => _pcMuted = v);
              core.input(const MediaInput(MediaKey.mute));
            },
          ),
        ]),

        const YfSection('Playing on PC'),
        YfCard(
          child: Wrap(
            alignment: WrapAlignment.spaceBetween,
            crossAxisAlignment: WrapCrossAlignment.center,
            spacing: YfSpace.s,
            runSpacing: YfSpace.s,
            children: [
              Row(
                mainAxisSize: MainAxisSize.min,
                spacing: YfSpace.m,
                children: [
                  const YfBadge(Ph.vinylRecord, size: 46),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text('Evening mix', style: YfType.strong.copyWith(color: p.ink)),
                      Text('Music app', style: YfType.caption.copyWith(color: p.inkSoft)),
                    ],
                  ),
                ],
              ),
              Row(
                mainAxisSize: MainAxisSize.min,
                spacing: YfSpace.xs,
                children: [
                  YfIconButton(
                    icon: Ph.skipBack,
                    label: 'Previous track',
                    onTap: () => core.input(const MediaInput(MediaKey.prev)),
                  ),
                  YfIconButton(
                    icon: _playingMedia ? Ph.pause : Ph.play,
                    label: _playingMedia ? 'Pause' : 'Play',
                    filled: true,
                    onTap: () {
                      setState(() => _playingMedia = !_playingMedia);
                      core.input(const MediaInput(MediaKey.play));
                    },
                  ),
                  YfIconButton(
                    icon: Ph.skipForward,
                    label: 'Next track',
                    onTap: () => core.input(const MediaInput(MediaKey.next)),
                  ),
                ],
              ),
            ],
          ),
        ),
      ],
    );
  }
}

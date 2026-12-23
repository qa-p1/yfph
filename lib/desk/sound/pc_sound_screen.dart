import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Computer Sound mixer, virtual mic, voice changer, and soundboard screen (`PCSound.png`).
class PcSoundScreen extends ConsumerStatefulWidget {
  const PcSoundScreen({super.key});

  @override
  ConsumerState<PcSoundScreen> createState() => _PcSoundScreenState();
}

class _PcSoundScreenState extends ConsumerState<PcSoundScreen> {
  final Map<String, double> _volumes = {
    'everything': 0.64,
    'mic': 0.78,
    'zoom': 0.70,
    'game': 0.80,
    'discord': 0.55,
    'music': 0.30,
    'soundboard': 0.48,
  };
  String _voice = 'deep';
  double _pitch = 38;
  double _echo = 18;

  static const _channels = <(String, String, IconData)>[
    ('everything', 'Everything', Ph.speakerHigh),
    ('mic', 'yfph Mic', Ph.microphone),
    ('zoom', 'Zoom', Ph.videoCamera),
    ('game', 'Game', Ph.gameController),
    ('discord', 'Discord', Ph.chats),
    ('music', 'Music', Ph.musicNotes),
    ('soundboard', 'Soundboard', Ph.megaphone),
  ];

  static const _voices = ['Me', 'Deep', 'High', 'Robot', 'Radio', 'Monster', 'Cave', 'Helium'];
  static const _clips = ['Applause', 'Drum roll', 'Air horn', 'Bell', 'Rimshot', 'Add'];

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;

    final primaryPhone = state.devices.where((d) => d.kind.isPhone).firstOrNull;
    final targetId = primaryPhone?.id ?? state.me.id;
    final micStatus = state.roles[targetId]?[RoleId.mic];
    final settings = micStatus?.settings ?? const <String, Object?>{};
    final denoise = settings['denoise'] as bool? ?? true;
    final steady = settings['steady'] as bool? ?? true;
    final micSetup = state.setup
        .where((s) => s.id == 'mic' && s.state != SetupState.ok)
        .firstOrNull;
    final isMac = state.me.kind == DeviceKind.macos;
    final visibleChannels = isMac ? _channels.take(2).toList() : _channels;

    final micCard = YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Text('yfph Mic', style: YfType.title.copyWith(color: p.ink)),
              const YfLive('Live'),
            ],
          ),
          StreamBuilder<List<double>>(
            stream: core.levels(RoleId.mic),
            builder: (_, snap) =>
                YfMeter(levels: snap.data ?? List<double>.filled(24, 0.35), height: 48),
          ),
          YfSwitchRow(
            icon: Ph.speakerSimpleSlash,
            title: 'Remove noise',
            value: denoise,
            onChanged: (v) => core.run(ChangeRole(targetId, RoleId.mic, {'denoise': v})),
          ),
          YfSwitchRow(
            icon: Ph.waves,
            title: 'Steady volume',
            value: steady,
            onChanged: (v) => core.run(ChangeRole(targetId, RoleId.mic, {'steady': v})),
          ),
        ],
      ),
    );

    final voiceCard = YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Voice changer', style: YfType.title.copyWith(color: p.ink)),
          YfChips<String>(
            choices: [for (final v in _voices) YfChoice(v.toLowerCase(), v)],
            value: _voice,
            onChanged: (v) {
              setState(() => _voice = v);
              core.run(ChangeRole(targetId, RoleId.mic, {'voice_fx': v}));
            },
          ),
          YfSliderRow(
            label: 'Pitch',
            value: _pitch,
            onChanged: (v) {
              setState(() => _pitch = v);
              core.run(ChangeRole(targetId, RoleId.mic, {'pitch': (v - 50) / 4}));
            },
          ),
          YfSliderRow(
            label: 'Echo',
            value: _echo,
            onChanged: (v) {
              setState(() => _echo = v);
              core.run(ChangeRole(targetId, RoleId.mic, {'echo_fx': v / 100}));
            },
          ),
        ],
      ),
    );

    final boardCard = YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Soundboard', style: YfType.title.copyWith(color: p.ink)),
          Wrap(
            spacing: YfSpace.s,
            runSpacing: YfSpace.s,
            children: [
              for (final clip in _clips)
                InlineButton(
                  label: clip,
                  onTap: () => core.run(RunButton('clip_${clip.toLowerCase()}')),
                ),
            ],
          ),
          Text(
            'Works with keys too, like Ctrl+1.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        ],
      ),
    );

    return YfPage(
      title: 'Sound',
      back: false,
      maxWidth: 1120,
      actions: [
        InlineButton(
          label: 'Send PC sound to phone',
          icon: Ph.headphones,
          onPage: true,
          onTap: () => core.run(StartRole(targetId, RoleId.pcSound)),
        ),
      ],
      children: [
        if (micSetup != null)
          YfCard(
            child: YfRow(
              icon: Ph.microphone,
              title: micSetup.title,
              detail: micSetup.why,
              trailing: InlineButton(
                label: 'Set up',
                primary: true,
                onTap: () => core.run(const RunSetup('mic')),
              ),
            ),
          ),
        if (isMac)
          Text(
            'macOS only allows controlling the main output volume without paid audio drivers.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        // Vertical mixer faders matching PCSound.png
        SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: Row(
            spacing: YfSpace.cards,
            children: [
              for (final ch in visibleChannels)
                _MixerFaderCard(
                  label: ch.$2,
                  icon: ch.$3,
                  value: _volumes[ch.$1] ?? 0.5,
                  onChanged: (v) {
                    setState(() => _volumes[ch.$1] = v);
                    if (ch.$1 == 'everything') {
                      core.run(SetVolume(v));
                    } else {
                      core.run(SaveSettings({'mixer_${ch.$1}': v}));
                    }
                  },
                ),
            ],
          ),
        ),
        LayoutBuilder(
          builder: (context, c) {
            if (c.maxWidth < 760) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.cards,
                children: [micCard, voiceCard, boardCard],
              );
            }
            return Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.cards,
              children: [
                Expanded(child: micCard),
                Expanded(child: voiceCard),
                Expanded(child: boardCard),
              ],
            );
          },
        ),
      ],
    );
  }
}

class _MixerFaderCard extends StatelessWidget {
  const _MixerFaderCard({
    required this.label,
    required this.icon,
    required this.value,
    required this.onChanged,
  });

  final String label;
  final IconData icon;
  final double value;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfCard(
      padding: const EdgeInsets.symmetric(horizontal: YfSpace.m, vertical: YfSpace.l),
      child: SizedBox(
        width: 96,
        child: Column(
          spacing: YfSpace.m,
          children: [
            Icon(icon, size: 20, color: p.accentText),
            Semantics(
              slider: true,
              label: '$label volume ${(value * 100).round()}%',
              child: GestureDetector(
                onVerticalDragUpdate: (d) {
                  final next = (value - d.delta.dy / 140).clamp(0.0, 1.0);
                  onChanged(next);
                },
                onTapDown: (d) {
                  final next = (1.0 - d.localPosition.dy / 140).clamp(0.0, 1.0);
                  onChanged(next);
                },
                child: Container(
                  width: 36,
                  height: 140,
                  decoration: BoxDecoration(
                    color: p.raised,
                    borderRadius: BorderRadius.circular(YfRadii.card),
                  ),
                  alignment: Alignment.bottomCenter,
                  child: FractionallySizedBox(
                    heightFactor: value.clamp(0.05, 1.0),
                    widthFactor: 1.0,
                    child: Container(
                      decoration: BoxDecoration(
                        color: p.accent,
                        borderRadius: BorderRadius.circular(YfRadii.card),
                      ),
                    ),
                  ),
                ),
              ),
            ),
            Text('${(value * 100).round()}%', style: YfType.strong.copyWith(color: p.ink)),
            Text(
              label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: YfType.caption.copyWith(color: p.inkSoft),
            ),
          ],
        ),
      ),
    );
  }
}

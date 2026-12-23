import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

class _VoicePreset {
  const _VoicePreset({
    required this.id,
    required this.name,
    required this.subtitle,
    required this.icon,
    required this.pitch,
    required this.size,
    required this.echo,
    required this.grit,
  });

  final String id;
  final String name;
  final String subtitle;
  final IconData icon;
  final double pitch;
  final double size;
  final double echo;
  final double grit;
}

const _builtInVoices = <_VoicePreset>[
  _VoicePreset(
    id: 'me',
    name: 'Me',
    subtitle: 'Your own voice',
    icon: Ph.user,
    pitch: 0,
    size: 0.50,
    echo: 0.0,
    grit: 0.0,
  ),
  _VoicePreset(
    id: 'deep',
    name: 'Deep',
    subtitle: 'Warm low voice',
    icon: Ph.arrowLineDown,
    pitch: -5,
    size: 0.78,
    echo: 0.0,
    grit: 0.08,
  ),
  _VoicePreset(
    id: 'high',
    name: 'High',
    subtitle: 'Light and bright',
    icon: Ph.arrowLineUp,
    pitch: 5,
    size: 0.25,
    echo: 0.0,
    grit: 0.0,
  ),
  _VoicePreset(
    id: 'robot',
    name: 'Robot',
    subtitle: 'Metal and buzz',
    icon: Ph.robot,
    pitch: -3,
    size: 0.62,
    echo: 0.18,
    grit: 0.40,
  ),
  _VoicePreset(
    id: 'radio',
    name: 'Radio',
    subtitle: 'Walkie-talkie',
    icon: Ph.radio,
    pitch: 0,
    size: 0.50,
    echo: 0.05,
    grit: 0.35,
  ),
  _VoicePreset(
    id: 'monster',
    name: 'Monster',
    subtitle: 'Big and gravelly',
    icon: Ph.ghost,
    pitch: -9,
    size: 0.90,
    echo: 0.28,
    grit: 0.55,
  ),
  _VoicePreset(
    id: 'cave',
    name: 'Cave',
    subtitle: 'Wide room echo',
    icon: Ph.mountains,
    pitch: -1,
    size: 0.60,
    echo: 0.65,
    grit: 0.0,
  ),
  _VoicePreset(
    id: 'helium',
    name: 'Helium',
    subtitle: 'Tiny and squeaky',
    icon: Ph.balloon,
    pitch: 10,
    size: 0.12,
    echo: 0.0,
    grit: 0.0,
  ),
  _VoicePreset(
    id: 'phone',
    name: 'Phone',
    subtitle: 'Old landline',
    icon: Ph.phone,
    pitch: 0,
    size: 0.48,
    echo: 0.0,
    grit: 0.22,
  ),
  _VoicePreset(
    id: 'alien',
    name: 'Alien',
    subtitle: 'Sci-fi shimmer',
    icon: Ph.alien,
    pitch: 4,
    size: 0.35,
    echo: 0.30,
    grit: 0.18,
  ),
  _VoicePreset(
    id: 'tune',
    name: 'Tune',
    subtitle: 'Snap to notes',
    icon: Ph.musicNote,
    pitch: 0,
    size: 0.45,
    echo: 0.12,
    grit: 0.0,
  ),
  _VoicePreset(
    id: 'old_film',
    name: 'Old film',
    subtitle: '1940s newsreel',
    icon: Ph.filmReel,
    pitch: 1,
    size: 0.42,
    echo: 0.08,
    grit: 0.45,
  ),
];

/// Voice changer screen (`Voice.png`, always dark, A1).
class VoiceScreen extends ConsumerStatefulWidget {
  const VoiceScreen({super.key});

  @override
  ConsumerState<VoiceScreen> createState() => _VoiceScreenState();
}

class _VoiceScreenState extends ConsumerState<VoiceScreen> {
  String _selectedId = 'robot';
  double _pitch = -3;
  double _size = 0.62;
  double _echo = 0.18;
  double _grit = 0.40;
  bool _previewing = false;
  final List<_VoicePreset> _custom = [];

  _VoicePreset get _current {
    for (final v in [..._builtInVoices, ..._custom]) {
      if (v.id == _selectedId) return v;
    }
    return _builtInVoices[3];
  }

  void _applyPreset(_VoicePreset v) {
    setState(() {
      _selectedId = v.id;
      _pitch = v.pitch;
      _size = v.size;
      _echo = v.echo;
      _grit = v.grit;
    });
    _pushVoice();
  }

  void _pushVoice() {
    final core = ref.read(coreProvider);
    final phoneId = core.now.me.id;
    core.run(
      ChangeRole(phoneId, RoleId.mic, {
        'voice_id': _selectedId,
        'pitch': _pitch,
        'size': _size,
        'echo': _echo,
        'grit': _grit,
      }),
    );
  }

  void _notice(String text) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  void _saveAsMine() {
    if (_custom.length >= 30) {
      _notice('You can save up to 30 custom voices.');
      return;
    }
    final n = _custom.length + 1;
    setState(() {
      _custom.add(
        _VoicePreset(
          id: 'mine_$n',
          name: 'Mine $n',
          subtitle: 'Custom voice',
          icon: Ph.sparkle,
          pitch: _pitch,
          size: _size,
          echo: _echo,
          grit: _grit,
        ),
      );
      _selectedId = 'mine_$n';
    });
    _notice('Saved as Mine $n');
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final micOn = state.roles[state.me.id]?[RoleId.mic]?.run == RoleRun.on;

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final active = _current;
          final live = micOn || _selectedId != 'me';
          return YfPage(
            title: 'Voice changer',
            actions: [if (live) const YfLive('On') else const YfPill('Off')],
            children: [
              // Hero Voice card with animated YfTide + waveform
              YfCard(
                progress: _selectedId == 'me' ? 0.15 : 0.62,
                active: live,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.s,
                  children: [
                    Text(active.name, style: YfType.heading.copyWith(color: p.ink)),
                    Text(active.subtitle, style: YfType.caption.copyWith(color: p.inkSoft)),
                    const SizedBox(height: YfSpace.xs),
                    StreamBuilder<List<double>>(
                      stream: core.levels(RoleId.mic),
                      builder: (context, snap) {
                        final bars = snap.data ?? List<double>.filled(24, 0.42);
                        return YfMeter(levels: bars, height: 42);
                      },
                    ),
                  ],
                ),
              ),

              // 3-column grid of the 12 voices (+ any saved custom voices)
              GridView.count(
                crossAxisCount: 3,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 1.0,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  for (final v in [..._builtInVoices, ..._custom])
                    _VoiceTile(
                      preset: v,
                      selected: v.id == _selectedId,
                      onTap: () => _applyPreset(v),
                    ),
                ],
              ),

              // Pitch / Size / Echo / Grit sliders card
              YfCard.rows([
                YfSliderRow(
                  label: 'Pitch',
                  value: _pitch,
                  min: -12,
                  max: 12,
                  unit: ' st',
                  labelWidth: 68,
                  onChanged: (v) {
                    setState(() => _pitch = v.roundToDouble());
                    _pushVoice();
                  },
                ),
                YfSliderRow(
                  label: 'Size',
                  value: _size * 100,
                  labelWidth: 68,
                  onChanged: (v) {
                    setState(() => _size = v / 100);
                    _pushVoice();
                  },
                ),
                YfSliderRow(
                  label: 'Echo',
                  value: _echo * 100,
                  labelWidth: 68,
                  onChanged: (v) {
                    setState(() => _echo = v / 100);
                    _pushVoice();
                  },
                ),
                YfSliderRow(
                  label: 'Grit',
                  value: _grit * 100,
                  labelWidth: 68,
                  onChanged: (v) {
                    setState(() => _grit = v / 100);
                    _pushVoice();
                  },
                ),
              ]),

              // Hear it first & Save as mine
              LayoutBuilder(
                builder: (context, box) {
                  final stack =
                      box.maxWidth < 310 || MediaQuery.textScalerOf(context).scale(14) > 18;
                  final hearBtn = YfQuietButton(
                    icon: Ph.ear,
                    label: _previewing ? 'Playing 4s…' : 'Hear it first',
                    onPage: true,
                    onTap: () {
                      setState(() => _previewing = !_previewing);
                      _notice(
                        _previewing
                            ? 'Recording 4 seconds to play back with ${active.name}'
                            : 'Preview stopped',
                      );
                    },
                  );
                  final saveBtn = YfQuietButton(
                    icon: Ph.plus,
                    label: 'Save as mine',
                    onPage: true,
                    onTap: _saveAsMine,
                  );
                  if (stack) {
                    return Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: YfSpace.cards,
                      children: [hearBtn, saveBtn],
                    );
                  }
                  return Row(
                    spacing: YfSpace.cards,
                    children: [
                      Expanded(child: hearBtn),
                      Expanded(child: saveBtn),
                    ],
                  );
                },
              ),

              Text(
                "Works in games, calls and recordings. It can't copy a real person's voice.",
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _VoiceTile extends StatelessWidget {
  const _VoiceTile({required this.preset, required this.selected, required this.onTap});

  final _VoicePreset preset;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPress(
      onTap: onTap,
      selected: selected,
      label: '${preset.name} voice',
      color: selected ? p.accent : p.surface,
      radius: YfRadii.card,
      haptic: true,
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.s),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            spacing: YfSpace.xs,
            children: [
              Icon(preset.icon, size: 26, color: selected ? p.onAccent : p.ink),
              Text(
                preset.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: YfType.strong.copyWith(color: selected ? p.onAccent : p.ink),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

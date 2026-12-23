import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

class _SoundPad {
  const _SoundPad({
    required this.id,
    required this.label,
    required this.icon,
    required this.page,
    required this.tone,
  });

  final String id;
  final String label;
  final IconData icon;
  final String page;
  final String tone; // accent, accentSoft, warn, warnSoft, surface, raised
}

const _defaultPads = <_SoundPad>[
  _SoundPad(
    id: 'applause',
    label: 'Applause',
    icon: Ph.handsClapping,
    page: 'Stream',
    tone: 'accent',
  ),
  _SoundPad(
    id: 'drum_roll',
    label: 'Drum roll',
    icon: Ph.musicNotes,
    page: 'Stream',
    tone: 'accentSoft',
  ),
  _SoundPad(id: 'air_horn', label: 'Air horn', icon: Ph.megaphone, page: 'Stream', tone: 'warn'),
  _SoundPad(id: 'crickets', label: 'Crickets', icon: Ph.moonStars, page: 'Stream', tone: 'surface'),
  _SoundPad(id: 'wrong', label: 'Wrong!', icon: Ph.xCircle, page: 'Stream', tone: 'raised'),
  _SoundPad(
    id: 'rimshot',
    label: 'Rimshot',
    icon: Ph.vinylRecord,
    page: 'Stream',
    tone: 'accentSoft',
  ),
  _SoundPad(id: 'suspense', label: 'Suspense', icon: Ph.ghost, page: 'Stream', tone: 'surface'),
  _SoundPad(id: 'intro_song', label: 'Intro song', icon: Ph.disc, page: 'Stream', tone: 'warnSoft'),
  _SoundPad(id: 'bell', label: 'Bell', icon: Ph.bell, page: 'Stream', tone: 'surface'),
  _SoundPad(id: 'level_up', label: 'Level up', icon: Ph.trophy, page: 'Stream', tone: 'accent'),
  _SoundPad(
    id: 'rain_loop',
    label: 'Rain loop',
    icon: Ph.cloudRain,
    page: 'Stream',
    tone: 'raised',
  ),
  _SoundPad(id: 'meme_horn', label: 'Air horn', icon: Ph.megaphone, page: 'Meme', tone: 'warn'),
  _SoundPad(id: 'meme_wrong', label: 'Wrong!', icon: Ph.xCircle, page: 'Meme', tone: 'raised'),
  _SoundPad(id: 'music_intro', label: 'Intro song', icon: Ph.disc, page: 'Music', tone: 'accent'),
  _SoundPad(
    id: 'music_rain',
    label: 'Rain loop',
    icon: Ph.cloudRain,
    page: 'Music',
    tone: 'surface',
  ),
];

/// Soundboard screen (`Soundboard.png`, always dark, A2).
class SoundboardScreen extends ConsumerStatefulWidget {
  const SoundboardScreen({super.key});

  @override
  ConsumerState<SoundboardScreen> createState() => _SoundboardScreenState();
}

class _SoundboardScreenState extends ConsumerState<SoundboardScreen> {
  String _category = 'Stream';
  String? _playingId = 'intro_song';
  double _inCall = 70;
  double _forMe = 40;
  bool _duckMic = true;
  final List<_SoundPad> _customPads = [];

  static const _categories = ['Stream', 'Meme', 'Music', 'Mine'];

  List<_SoundPad> get _visiblePads {
    if (_category == 'Mine') return _customPads;
    return [
      for (final s in _defaultPads)
        if (s.page == _category) s,
    ];
  }

  void _notice(String text) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  void _play(_SoundPad pad) {
    setState(() => _playingId = pad.id);
    final core = ref.read(coreProvider);
    core.run(RunButton('sound_${pad.id}'));
  }

  void _stopAll() {
    setState(() => _playingId = null);
    final core = ref.read(coreProvider);
    core.run(const RunButton('sound_stop_all'));
    _notice('All sounds stopped');
  }

  void _addCustom() {
    final idx = _customPads.length + 1;
    setState(() {
      _customPads.add(
        _SoundPad(
          id: 'custom_$idx',
          label: 'Clip $idx',
          icon: Ph.musicNote,
          page: 'Mine',
          tone: 'surface',
        ),
      );
      _category = 'Mine';
    });
    _notice('Added Clip $idx');
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final pads = _visiblePads;
          return YfPage(
            title: 'Soundboard',
            actions: [
              YfIconButton(
                icon: Ph.microphone,
                label: 'Microphone',
                onTap: () => core.run(ChangeRole(core.now.me.id, RoleId.mic, {'duck': _duckMic})),
              ),
            ],
            children: [
              // Category chips
              YfChips<String>(
                scroll: true,
                value: _category,
                choices: [for (final c in _categories) YfChoice(c, c)],
                onChanged: (c) => setState(() => _category = c),
              ),

              // 3-column coloured sound pads + Add tile
              GridView.count(
                crossAxisCount: 3,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 0.96,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  for (final pad in pads)
                    _SoundTile(pad: pad, playing: _playingId == pad.id, onTap: () => _play(pad)),
                  YfTile(
                    label: 'Add',
                    icon: Ph.plus,
                    color: p.surface,
                    onColor: p.ink,
                    onTap: _addCustom,
                  ),
                ],
              ),

              // Dual volumes (In call / For me) + Lower my mic toggle
              YfCard.rows([
                YfSliderRow(
                  icon: Ph.users,
                  label: 'In call',
                  labelWidth: 68,
                  value: _inCall,
                  onChanged: (v) => setState(() => _inCall = v),
                ),
                YfSliderRow(
                  icon: Ph.headphones,
                  label: 'For me',
                  labelWidth: 68,
                  value: _forMe,
                  onChanged: (v) => setState(() => _forMe = v),
                ),
                YfSwitchRow(
                  icon: Ph.microphone,
                  title: 'Lower my mic while a clip plays',
                  value: _duckMic,
                  onChanged: (v) => setState(() => _duckMic = v),
                ),
              ]),

              // Stop all sounds
              YfQuietButton(icon: Ph.stop, label: 'Stop all sounds', danger: true, onTap: _stopAll),
            ],
          );
        },
      ),
    );
  }
}

class _SoundTile extends StatelessWidget {
  const _SoundTile({required this.pad, required this.playing, required this.onTap});

  final _SoundPad pad;
  final bool playing;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final (bg, fg) = switch (pad.tone) {
      'accent' => (p.accent, p.onAccent),
      'accentSoft' => (p.accentSoft, p.accentText),
      'warn' => (p.warn, p.onAccent),
      'warnSoft' => (p.warnSoft, p.warn),
      'raised' => (p.raised, p.ink),
      _ => (p.surface, p.ink),
    };

    return YfTile(
      label: pad.label,
      icon: pad.icon,
      color: bg,
      onColor: fg,
      selected: playing,
      progress: playing ? 0.55 : null,
      onTap: onTap,
    );
  }
}

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/pads/decks.dart';
import 'package:yfph/phone/pads/pad_grid.dart';
import 'package:yfph/phone/pads/piano.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';

enum _Tab { pads, piano, dj }

/// Pads, piano and decks that play on the computer (`Pads.png`, always dark).
class PadsScreen extends ConsumerStatefulWidget {
  const PadsScreen({super.key});

  @override
  ConsumerState<PadsScreen> createState() => _PadsScreenState();
}

class _PadsScreenState extends ConsumerState<PadsScreen> {
  late final CoreApi _core;
  _Tab _tab = _Tab.pads;
  int _octave = 4;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    _tab = _Tab.values.asNameMap()[ref.keptNow('pads.tab', '')] ?? _Tab.pads;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && ref.read(reachableProvider) != null) {
        unawaited(ref.startRole(context, RoleId.pads));
      }
    });
  }

  @override
  void dispose() {
    unawaited(_core.run(StopRole(_core.now.me.id, RoleId.pads)).catchError((Object _) {}));
    super.dispose();
  }

  void _set(String key, Object v) => _core.hint('pads.set', {key: v});

  Future<void> _record(bool on) async {
    await tryIt(context, () async {
      final got = await _core.ask('pads.rec', {'on': on});
      final name = got['name'];
      if (mounted && name is String) say(context, 'Saved in Music, yfph on ${ref.pcName}: $name');
    });
  }

  Widget _piano(Map<String, Object?> news) => LayoutBuilder(
    builder: (context, box) {
      final whites = (box.maxWidth / 40).floor().clamp(7, 21);
      final all = !news.yes('snap');
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.center,
            spacing: YfSpace.l,
            children: [
              YfIconButton(
                icon: Ph.caretLeft,
                label: 'Lower',
                onTap: _octave > 1 ? () => setState(() => _octave--) : null,
              ),
              Text('From C$_octave', style: YfType.strong.copyWith(color: context.yf.ink)),
              YfIconButton(
                icon: Ph.caretRight,
                label: 'Higher',
                onTap: _octave < 7 ? () => setState(() => _octave++) : null,
              ),
            ],
          ),
          Piano(
            // New keys below a finger must not keep the old ones held.
            key: ValueKey(_octave),
            from: (_octave + 1) * 12,
            whites: whites,
            steps: {
              if (all)
                for (var i = 0; i < 12; i++) i
              else
                for (final s in news['steps'] as List<Object?>? ?? const [])
                  if (s is num) s.toInt(),
            },
            onPlay: (n, v) => _core.hint('pads.hit', {'key': n, 'v': v}),
          ),
        ],
      );
    },
  );

  Widget _where(Map<String, Object?> news, String pc) {
    final midi = news.yes('midi');
    return YfPress(
      onTap: () => unawaited(
        showYfSheet<void>(
          context,
          builder: (_) => _WhereSheet(core: _core, pc: pc),
        ),
      ),
      label: 'Where it plays',
      child: YfPill(midi ? 'MIDI to $pc' : 'Plays on $pc', accent: true),
    );
  }

  @override
  Widget build(BuildContext context) {
    final news = ref.watch(topicProvider('pads'));
    final reachable = ref.watch(reachableProvider) != null;
    final pc = ref.pcName;
    return DarkPage(
      builder: (context) {
        final p = context.yf;
        final trouble = news?['sound_error'] as String?;
        final rec = news?['rec'] as num?;
        return YfPage(
          title: 'Music pads',
          actions: [if (news != null) _where(news, pc)],
          children: [
            if (!reachable)
              const YfEmpty(
                icon: Ph.plugs,
                title: 'No computer connected',
                detail: 'The pads play on your computer and in its music apps. Connect it first.',
              )
            else ...[
              YfSegmented<_Tab>(
                values: _Tab.values,
                labels: const ['Pads', 'Piano', 'DJ'],
                value: _tab,
                onChanged: (t) {
                  setState(() => _tab = t);
                  ref.keep('pads.tab', t.name);
                },
              ),
              if (news == null)
                const SizedBox(height: 320, child: Center(child: CircularProgressIndicator()))
              else ...[
                if (trouble != null) Text(trouble, style: YfType.caption.copyWith(color: p.warn)),
                switch (_tab) {
                  _Tab.pads => PadGrid(
                    pads: news.maps('pads'),
                    beat: news.yes('beat'),
                    onPlay: (i, v) => _core.hint('pads.hit', {'pad': i, 'v': v}),
                  ),
                  _Tab.piano => _piano(news),
                  _Tab.dj => Decks(news: news, core: _core),
                },
                YfCard.rows([
                  LiveSlider(
                    label: 'Filter',
                    value: news.num0('filter') * 100,
                    onMoving: (v) => _set('filter', v / 100),
                    onChanged: (v) => _set('filter', v / 100),
                  ),
                  LiveSlider(
                    label: 'Reverb',
                    value: news.num0('reverb') * 100,
                    onMoving: (v) => _set('reverb', v / 100),
                    onChanged: (v) => _set('reverb', v / 100),
                  ),
                  if (_tab != _Tab.dj)
                    LiveSlider(
                      label: 'Tempo',
                      min: 60,
                      max: 200,
                      unit: 'bpm',
                      value: news.num0('tempo', 120).clamp(60, 200),
                      onMoving: (v) => _set('tempo', v),
                      onChanged: (v) => _set('tempo', v),
                    ),
                ]),
                if (_tab != _Tab.dj)
                  YfCard.rows([
                    YfSwitchRow(
                      icon: Ph.note,
                      title: 'Snap to scale',
                      detail: 'Only notes that fit',
                      value: news.yes('snap'),
                      onChanged: (v) => _set('snap', v),
                    ),
                    YfRow(
                      icon: Ph.musicNotes,
                      title: 'Scale',
                      trailing: InlineButton(
                        label: news.str('scale_name'),
                        onTap: () => unawaited(
                          showYfSheet<void>(
                            context,
                            builder: (_) => _ScaleSheet(core: _core, news: news),
                          ),
                        ),
                      ),
                    ),
                    YfSwitchRow(
                      icon: Ph.record,
                      title: 'Record as MIDI',
                      detail: rec != null
                          ? 'Recording, ${rec ~/ 60}:${(rec.toInt() % 60).toString().padLeft(2, '0')}'
                          : news['kept'] is String
                          ? 'Saved: ${news['kept']}'
                          : null,
                      value: rec != null,
                      onChanged: (v) => unawaited(_record(v)),
                    ),
                  ]),
              ],
            ],
          ],
        );
      },
    );
  }
}

const _scales = {
  'major': 'Major',
  'minor': 'Minor',
  'major_five': 'Major, five notes',
  'minor_five': 'Minor, five notes',
  'blues': 'Blues',
  'dorian': 'Dorian',
};

class _ScaleSheet extends StatefulWidget {
  const _ScaleSheet({required this.core, required this.news});

  final CoreApi core;
  final Map<String, Object?> news;

  @override
  State<_ScaleSheet> createState() => _ScaleSheetState();
}

class _ScaleSheetState extends State<_ScaleSheet> {
  late int _root = widget.news.num0('root').toInt();
  late String _scale = widget.news.str('scale', 'minor');

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: YfSpace.l,
    children: [
      Text('Scale', style: YfType.heading.copyWith(color: context.yf.ink)),
      YfChips<int>(
        value: _root,
        choices: [for (var i = 0; i < 12; i++) YfChoice(i, noteName(i))],
        onChanged: (r) {
          setState(() => _root = r);
          widget.core.hint('pads.set', {'root': r});
        },
      ),
      YfChips<String>(
        value: _scale,
        choices: [for (final e in _scales.entries) YfChoice(e.key, e.value)],
        onChanged: (s) {
          setState(() => _scale = s);
          widget.core.hint('pads.set', {'scale': s});
        },
      ),
      Text(
        'With "Snap to scale" on, a wrong key plays the nearest right note.',
        style: YfType.caption.copyWith(color: context.yf.inkSoft),
      ),
    ],
  );
}

/// The speakers of the computer, and the music app that hears the notes.
class _WhereSheet extends ConsumerStatefulWidget {
  const _WhereSheet({required this.core, required this.pc});

  final CoreApi core;
  final String pc;

  @override
  ConsumerState<_WhereSheet> createState() => _WhereSheetState();
}

class _WhereSheetState extends ConsumerState<_WhereSheet> {
  Map<String, Object?>? _ports;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => unawaited(_look()));
  }

  Future<void> _look() => tryIt(context, () async {
    final got = await widget.core.ask('pads.ports');
    if (mounted) setState(() => _ports = got);
  });

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final news = ref.watch(topicProvider('pads')) ?? const {};
    final ports = _ports;
    final own = ports?.yes('own') ?? false;
    final names = [
      for (final n in ports?['ports'] as List<Object?>? ?? const [])
        if (n is String) n,
    ];
    final now = news.str('port');
    final error = news['midi_error'] as String?;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.l,
      children: [
        Text('Where it plays', style: YfType.heading.copyWith(color: p.ink)),
        YfSwitchRow(
          icon: Ph.speakerHigh,
          title: 'Sounds of yfph',
          detail: 'On the speakers of ${widget.pc}. Off when a music app plays the notes.',
          value: news.yes('sound', or: true),
          onChanged: (v) => widget.core.hint('pads.set', {'sound': v}),
        ),
        Text('MIDI for music apps', style: YfType.strong.copyWith(color: p.ink)),
        if (ports == null)
          const SizedBox(height: 60, child: Center(child: CircularProgressIndicator()))
        else ...[
          YfChips<String>(
            value: now,
            choices: [
              if (own) const YfChoice('own', 'As "yfph"'),
              for (final n in {...names, if (now.isNotEmpty && now != 'own') now}) YfChoice(n, n),
              const YfChoice('', 'Off'),
            ],
            onChanged: (n) => widget.core.hint('pads.set', {'port': n}),
          ),
          Text(
            error ??
                (own
                    ? 'Choose "yfph" as the MIDI input in your music app.'
                    : 'Windows gives apps no MIDI port of their own. Install a free loopback port, like '
                          'loopMIDI, choose it here, and choose it as the input in your music app.'),
            style: YfType.caption.copyWith(color: error == null ? p.inkSoft : p.warn),
          ),
        ],
      ],
    );
  }
}

import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// Two decks and the crossfader between them.
class Decks extends StatelessWidget {
  const Decks({super.key, required this.news, required this.core});

  final Map<String, Object?> news;
  final CoreApi core;

  @override
  Widget build(BuildContext context) {
    final decks = news.maps('decks');
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.cards,
      children: [
        LayoutBuilder(
          builder: (context, box) {
            final cards = [
              for (final (i, d) in decks.indexed)
                _DeckCard(
                  at: i,
                  deck: d,
                  other: decks.length == 2 && decks[1 - i]['title'] != null,
                  core: core,
                ),
            ];
            return box.maxWidth > 620
                ? Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: YfSpace.cards,
                    children: [for (final c in cards) Expanded(child: c)],
                  )
                : Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: YfSpace.cards,
                    children: cards,
                  );
          },
        ),
        YfCard(
          child: Row(
            spacing: YfSpace.s,
            children: [
              Text('A', style: YfType.strong.copyWith(color: context.yf.ink)),
              Expanded(
                child: _Fader(
                  label: 'Crossfade',
                  value: news.num0('cross', .5),
                  onChanged: (v) => core.hint('pads.set', {'cross': v}),
                ),
              ),
              Text('B', style: YfType.strong.copyWith(color: context.yf.ink)),
            ],
          ),
        ),
      ],
    );
  }
}

/// A slider that follows the finger, and the computer when no finger is on it.
class _Fader extends StatefulWidget {
  const _Fader({
    required this.label,
    required this.value,
    required this.onChanged,
    this.onlyAtEnd = false,
  });

  final String label;
  final double value;
  final ValueChanged<double> onChanged;
  final bool onlyAtEnd;

  @override
  State<_Fader> createState() => _FaderState();
}

class _FaderState extends State<_Fader> {
  double? _held;

  @override
  Widget build(BuildContext context) => Semantics(
    label: widget.label,
    child: Slider(
      value: (_held ?? widget.value).clamp(0.0, 1.0),
      onChanged: (v) {
        setState(() => _held = v);
        if (!widget.onlyAtEnd) widget.onChanged(v);
      },
      onChangeEnd: (v) {
        widget.onChanged(v);
        // The computer tells the new place a moment later.
        Timer(const Duration(milliseconds: 300), () {
          if (mounted) setState(() => _held = null);
        });
      },
    ),
  );
}

String _time(double secs) {
  final s = secs.round();
  return '${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}';
}

class _DeckCard extends StatelessWidget {
  const _DeckCard({required this.at, required this.deck, required this.other, required this.core});

  final int at;
  final Map<String, Object?> deck;
  final bool other;
  final CoreApi core;

  void _do(String what, [double? v]) => core.hint('pads.deck', {'deck': at, 'do': what, 'v': ?v});

  Future<void> _choose(BuildContext context) => showYfSheet<void>(
    context,
    builder: (_) => SongSheet(deck: at, core: core),
  );

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final title = deck['title'] as String?;
    final loading = deck.yes('loading');
    final plays = deck.yes('plays');
    final secs = deck.num0('secs');
    final letter = at == 0 ? 'A' : 'B';
    final round = deck.num0('round');
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Row(
            spacing: YfSpace.m,
            children: [
              _Record(letter: letter, at: deck.num0('at') * secs, plays: plays),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      loading ? 'Loading…' : title ?? 'Deck $letter',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: YfType.strong.copyWith(color: p.ink),
                    ),
                    Text(
                      title == null
                          ? 'No song yet'
                          : '${deck.num0('bpm').toStringAsFixed(1)} bpm, '
                                '${_time(deck.num0('at') * secs)} of ${_time(secs)}',
                      maxLines: 2,
                      style: YfType.caption.copyWith(color: p.inkSoft),
                    ),
                  ],
                ),
              ),
              YfIconButton(
                icon: Ph.musicNotesPlus,
                label: 'Song for deck $letter',
                onTap: loading ? null : () => unawaited(_choose(context)),
              ),
            ],
          ),
          if (title != null) ...[
            _Fader(
              label: 'Place in the song',
              value: deck.num0('at'),
              onlyAtEnd: true,
              onChanged: (v) => _do('seek', v),
            ),
            _Buttons([
              InlineButton(
                label: plays ? 'Pause' : 'Play',
                primary: true,
                onTap: () => _do(plays ? 'pause' : 'play'),
              ),
              InlineButton(label: 'Cue', onTap: () => _do('cue')),
              InlineButton(label: 'Sync', onTap: other ? () => _do('sync') : null),
            ]),
            YfChips<int>(
              inCard: true,
              scroll: true,
              value: round.round(),
              choices: const [
                YfChoice(0, 'No loop'),
                YfChoice(1, '1 beat'),
                YfChoice(2, '2'),
                YfChoice(4, '4'),
                YfChoice(8, '8'),
                YfChoice(16, '16'),
              ],
              onChanged: (n) => _do('round', n.toDouble()),
            ),
            LiveSlider(
              icon: Ph.gauge,
              label: 'Speed',
              labelWidth: 64,
              min: 80,
              max: 120,
              value: (deck.num0('speed', 1) * 100).clamp(80, 120),
              onMoving: (v) => _do('speed', v / 100),
              onChanged: (v) => _do('speed', v / 100),
            ),
            LiveSlider(
              icon: Ph.speakerHigh,
              label: 'Volume',
              labelWidth: 64,
              value: deck.num0('volume', 1) * 100,
              onMoving: (v) => _do('volume', v / 100),
              onChanged: (v) => _do('volume', v / 100),
            ),
          ],
        ],
      ),
    );
  }
}

/// Buttons beside each other, or below each other where the text is large.
class _Buttons extends StatelessWidget {
  const _Buttons(this.buttons);

  final List<Widget> buttons;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) => box.maxWidth < MediaQuery.textScalerOf(context).scale(260)
        ? Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.s,
            children: buttons,
          )
        : Row(
            spacing: YfSpace.s,
            children: [for (final b in buttons) Expanded(child: b)],
          ),
  );
}

/// A record that turns once in 1.8 seconds, like a real one.
class _Record extends StatelessWidget {
  const _Record({required this.letter, required this.at, required this.plays});

  final String letter;
  final double at;
  final bool plays;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return ExcludeSemantics(
      child: AnimatedRotation(
        turns: at / 1.8,
        // News comes eight times a second.
        duration: plays ? const Duration(milliseconds: 130) : Duration.zero,
        child: Container(
          width: 48,
          height: 48,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            shape: BoxShape.circle,
            color: p.bg,
            border: Border.all(color: p.raised, width: 6),
          ),
          child: Text(letter, style: YfType.strong.copyWith(color: p.accent)),
        ),
      ),
    );
  }
}

/// The songs of the computer, and one from this phone.
class SongSheet extends StatefulWidget {
  const SongSheet({super.key, required this.deck, required this.core});

  final int deck;
  final CoreApi core;

  @override
  State<SongSheet> createState() => _SongSheetState();
}

class _SongSheetState extends State<SongSheet> {
  List<Map<String, Object?>>? _songs;
  bool _any = true;
  String _find = '';
  double? _sending;
  String? _loading;
  Timer? _wait;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => unawaited(_look()));
  }

  @override
  void dispose() {
    _wait?.cancel();
    super.dispose();
  }

  Future<void> _look() async {
    final find = _find;
    await tryIt(context, () async {
      final got = await widget.core.ask(
        'pads.songs',
        {'find': find},
        '',
        const Duration(seconds: 30),
      );
      if (!mounted || find != _find) return;
      setState(() {
        _songs = got.maps('songs');
        _any = got.yes('any', or: true);
      });
    });
  }

  Future<void> _load(Map<String, Object?> v) async {
    setState(() => _loading = v.str('id', 'up'));
    final ok = await tryIt(
      context,
      () => widget.core.ask(
        'pads.load',
        {'deck': widget.deck, ...v},
        '',
        const Duration(seconds: 60),
      ),
    );
    if (!mounted) return;
    setState(() => _loading = null);
    if (ok) Navigator.of(context).pop();
  }

  Future<void> _fromPhone() async {
    final f = await pickFile(kinds: const ['mp3', 'm4a', 'flac', 'ogg', 'wav', 'aac']);
    if (f == null || !mounted) return;
    setState(() => _sending = 0);
    String? id;
    final ok = await tryIt(context, () async {
      id = await sendFile(
        widget.core,
        f.bytes,
        onDone: (d) {
          if (mounted) setState(() => _sending = d);
        },
      );
    });
    if (!mounted) return;
    setState(() => _sending = null);
    if (ok) await _load({'upload': id, 'name': f.name});
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final songs = _songs;
    final busy = _loading != null || _sending != null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      spacing: YfSpace.l,
      children: [
        Text(
          'Song for deck ${widget.deck == 0 ? 'A' : 'B'}',
          style: YfType.heading.copyWith(color: p.ink),
        ),
        YfQuietButton(
          icon: Ph.deviceMobile,
          label: _sending == null ? 'From this phone' : 'Sending ${(_sending! * 100).round()}%',
          onTap: busy ? null : () => unawaited(_fromPhone()),
        ),
        TextField(
          decoration: const InputDecoration(
            labelText: 'Find in the music on the computer',
            prefixIcon: Icon(Ph.magnifyingGlass),
          ),
          textInputAction: TextInputAction.search,
          onTapOutside: (_) => FocusScope.of(context).unfocus(),
          onChanged: (s) {
            _find = s.trim();
            _wait?.cancel();
            _wait = Timer(const Duration(milliseconds: 250), () => unawaited(_look()));
          },
        ),
        if (songs == null)
          const SizedBox(height: 120, child: Center(child: CircularProgressIndicator()))
        else if (songs.isEmpty)
          Text(
            _any ? 'Nothing found.' : 'The Music folder of the computer has no songs yet. Files of streaming apps cannot be played here.',
            style: YfType.body.copyWith(color: p.inkSoft),
          )
        else
          SizedBox(
            height: 320,
            child: ListView.builder(
              itemCount: songs.length,
              itemBuilder: (context, i) => YfRow(
                icon: Ph.musicNote,
                title: songs[i].str('name'),
                detail: songs[i].str('folder'),
                trailing: _loading == songs[i]['id']
                    ? const SizedBox.square(
                        dimension: 20,
                        child: CircularProgressIndicator(strokeWidth: 2.5),
                      )
                    : const SizedBox.shrink(),
                onTap: busy ? null : () => unawaited(_load({'id': songs[i]['id']})),
              ),
            ),
          ),
      ],
    );
  }
}

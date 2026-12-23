import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/phone/shoot/film_roll.dart';

/// The photos of a stop motion: play them, take some out, put them in another order.
Future<void> showFilmRoll(BuildContext context, FilmRoll roll, int fps) => showYfSheet<void>(
  context,
  builder: (context) => _Roll(roll: roll, fps: fps),
);

class _Roll extends StatefulWidget {
  const _Roll({required this.roll, required this.fps});

  final FilmRoll roll;
  final int fps;

  @override
  State<_Roll> createState() => _RollState();
}

class _RollState extends State<_Roll> {
  int _at = 0;
  Timer? _play;

  @override
  void dispose() {
    _play?.cancel();
    super.dispose();
  }

  void _toggle() {
    if (_play != null) {
      _play!.cancel();
      setState(() => _play = null);
      return;
    }
    setState(() {
      if (_at >= widget.roll.count - 1) _at = 0;
      _play = Timer.periodic(Duration(microseconds: 1000000 ~/ widget.fps), (_) {
        final n = widget.roll.count;
        if (n == 0) return;
        setState(() => _at = (_at + 1) % n);
      });
    });
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.roll,
    builder: (context, _) {
      final p = context.yf;
      final shots = widget.roll.shots;
      if (shots.isEmpty) {
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Text('No photos yet', style: YfType.heading.copyWith(color: p.ink)),
            Text(
              'Take one, move things a little, and take the next.',
              style: YfType.body.copyWith(color: p.inkSoft),
            ),
          ],
        );
      }
      final at = _at.clamp(0, shots.length - 1);
      final playing = _play != null;
      void move(int by) {
        widget.roll.move(at, at + by);
        setState(() => _at = (at + by).clamp(0, shots.length - 1));
      }

      return Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Your photos', style: YfType.heading.copyWith(color: p.ink)),
          ClipRRect(
            borderRadius: BorderRadius.circular(YfRadii.card),
            child: SizedBox(
              height: 260,
              child: ColoredBox(
                color: p.surface,
                child: Image.file(
                  shots[at].file,
                  key: ValueKey(shots[at].n),
                  fit: BoxFit.contain,
                  gaplessPlayback: true,
                  cacheHeight: 780,
                  semanticLabel: 'Photo ${at + 1}',
                ),
              ),
            ),
          ),
          Row(
            children: [
              YfIconButton(
                icon: playing ? PhFill.pause : PhFill.play,
                label: playing ? 'Pause' : 'Play',
                onTap: _toggle,
              ),
              Expanded(
                child: Slider(
                  value: at.toDouble(),
                  max: (shots.length - 1).clamp(1, 1 << 20).toDouble(),
                  semanticFormatterCallback: (v) => 'Photo ${v.round() + 1}',
                  onChanged: (v) => setState(() => _at = v.round().clamp(0, shots.length - 1)),
                ),
              ),
              Text(
                '${at + 1} of ${shots.length}',
                style: YfType.numberSmall.copyWith(color: p.inkSoft),
              ),
            ],
          ),
          if (!playing)
            Wrap(
              alignment: WrapAlignment.spaceBetween,
              children: [
                YfIconButton(
                  icon: Ph.arrowLeft,
                  label: 'Move it one earlier',
                  onTap: at > 0 ? () => move(-1) : null,
                ),
                YfIconButton(
                  icon: Ph.arrowRight,
                  label: 'Move it one later',
                  onTap: at < shots.length - 1 ? () => move(1) : null,
                ),
                YfIconButton(
                  icon: Ph.trash,
                  label: 'Take this photo out',
                  onTap: () => widget.roll.removeAt(at),
                ),
              ],
            ),
        ],
      );
    },
  );
}

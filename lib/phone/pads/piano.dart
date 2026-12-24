import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/phone/pads/pad_grid.dart';
import 'package:yfph/phone/pads/touch_force.dart';

const _black = {1, 3, 6, 8, 10};
const _names = ['C', 'C#', 'D', 'Eb', 'E', 'F', 'F#', 'G', 'Ab', 'A', 'Bb', 'B'];

String noteName(int note) => _names[note % 12];

/// The keys of a piano from [from] on, which is a white key. A finger may slide over them.
class Piano extends StatefulWidget {
  const Piano({
    super.key,
    required this.from,
    required this.whites,
    required this.steps,
    required this.onPlay,
    this.height = 220,
  });

  final int from;

  /// How many white keys are there.
  final int whites;

  /// The notes of the scale. The others are dim. All of them where that is off.
  final Set<int> steps;
  final Play onPlay;
  final double height;

  @override
  State<Piano> createState() => _PianoState();
}

class _PianoState extends State<Piano> {
  final _fingers = <int, int>{};
  final _force = TouchForce();
  final _strong = <int, double>{};
  Size _size = Size.zero;

  List<int> get _whites {
    final out = <int>[];
    for (var n = widget.from; out.length < widget.whites; n++) {
      if (!_black.contains(n % 12)) out.add(n);
    }
    return out;
  }

  /// The key below a finger. Black keys are above the white ones and a bit narrower.
  int? _keyAt(Offset at) {
    if (at.dy < 0 || at.dy > _size.height) return null;
    final whites = _whites;
    final wide = _size.width / whites.length;
    if (at.dy < _size.height * .6) {
      final edge = (at.dx / wide).round();
      if (edge > 0 && edge < whites.length && (at.dx - edge * wide).abs() < wide * .3) {
        final n = whites[edge - 1] + 1;
        if (_black.contains(n % 12)) return n;
      }
    }
    final i = (at.dx / wide).floor();
    return i < 0 || i >= whites.length ? null : whites[i];
  }

  void _move(int finger, Offset at) {
    final now = _keyAt(at), old = _fingers[finger];
    if (now == old) return;
    setState(() {
      if (now == null) {
        _fingers.remove(finger);
      } else {
        _fingers[finger] = now;
      }
    });
    if (old != null && !_fingers.containsValue(old)) widget.onPlay(old, 0);
    if (now != null) widget.onPlay(now, _strong[finger] ?? .8);
  }

  void _up(int finger) {
    _strong.remove(finger);
    final old = _fingers.remove(finger);
    if (old == null) return;
    setState(() {});
    if (!_fingers.containsValue(old)) widget.onPlay(old, 0);
  }

  @override
  void dispose() {
    for (final n in _fingers.values.toSet()) {
      widget.onPlay(n, 0);
    }
    super.dispose();
  }

  Widget _key(BuildContext context, int note, {required bool black}) {
    final p = context.yf;
    final held = _fingers.containsValue(note);
    final ours = widget.steps.contains(note % 12);
    final base = black ? p.bg : p.ink;
    return Semantics(
      button: true,
      label:
          '${noteName(note).replaceFirst('#', ' sharp').replaceFirst('b', ' flat')} ${note ~/ 12 - 1}',
      onTap: () {
        widget.onPlay(note, .8);
        widget.onPlay(note, 0);
      },
      excludeSemantics: true,
      child: AnimatedContainer(
        duration: const Duration(milliseconds: 60),
        margin: const EdgeInsets.symmetric(horizontal: 1.5),
        padding: const EdgeInsets.only(bottom: 10),
        alignment: Alignment.bottomCenter,
        decoration: BoxDecoration(
          color: held
              ? p.accent
              : ours
              ? base
              : Color.lerp(base, p.surface, .55),
          border: black ? Border.all(color: p.raised, width: 1.5) : null,
          borderRadius: const BorderRadius.vertical(bottom: Radius.circular(YfRadii.chip)),
        ),
        child: black || note % 12 != 0
            ? null
            : FittedBox(
                child: Text(
                  'C${note ~/ 12 - 1}',
                  style: YfType.caption.copyWith(color: held ? p.onAccent : p.bg),
                ),
              ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) => PlayArea(
    child: Listener(
      behavior: HitTestBehavior.opaque,
      onPointerDown: (e) {
        _strong[e.pointer] = _force.of(e);
        _move(e.pointer, e.localPosition);
      },
      onPointerMove: (e) => _move(e.pointer, e.localPosition),
      onPointerUp: (e) => _up(e.pointer),
      onPointerCancel: (e) => _up(e.pointer),
      child: SizedBox(
        height: widget.height,
        child: LayoutBuilder(
          builder: (context, box) {
            _size = box.biggest;
            final whites = _whites;
            final wide = _size.width / whites.length;
            return Stack(
              children: [
                for (final (i, n) in whites.indexed)
                  Positioned(
                    left: i * wide,
                    width: wide,
                    top: 0,
                    bottom: 0,
                    child: _key(context, n, black: false),
                  ),
                for (final (i, n) in whites.indexed)
                  if (i < whites.length - 1 && _black.contains((n + 1) % 12))
                    Positioned(
                      left: (i + .7) * wide,
                      width: wide * .6,
                      top: 0,
                      height: _size.height * .6,
                      child: _key(context, n + 1, black: true),
                    ),
              ],
            );
          },
        ),
      ),
    ),
  );
}

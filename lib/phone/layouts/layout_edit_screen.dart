import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/pad/layout.dart';
import 'package:yfph/phone/gamepad/layouts_store.dart';
import 'package:yfph/ui/landscape.dart';
import 'package:yfph/ui/pad_surface.dart';
import 'package:yfph/ui/parts.dart';

/// What can be added, with what it is called.
const _parts = <(String, PadPart)>[
  ('Left stick', PadPart(kind: 'stick', at: Rect.fromLTWH(0, 0, .18, .4), args: {'do': 'left'})),
  ('Right stick', PadPart(kind: 'stick', at: Rect.fromLTWH(0, 0, .16, .36), args: {'do': 'right'})),
  ('D-pad', PadPart(kind: 'dpad', at: Rect.fromLTWH(0, 0, .17, .37))),
  ('Y B A X', PadPart(kind: 'face', at: Rect.fromLTWH(0, 0, .23, .5))),
  ('Steering wheel', PadPart(kind: 'wheel', at: Rect.fromLTWH(0, 0, .28, .6))),
  ('Gears', PadPart(kind: 'gears', at: Rect.fromLTWH(0, 0, .25, .18))),
  (
    'Gas',
    PadPart(kind: 'pedal', at: Rect.fromLTWH(0, 0, .13, .5), args: {'do': 'rt', 'label': 'Gas'}),
  ),
  (
    'Brake',
    PadPart(kind: 'pedal', at: Rect.fromLTWH(0, 0, .12, .5), args: {'do': 'lt', 'label': 'Brake'}),
  ),
  (
    'Throttle',
    PadPart(
      kind: 'throttle',
      at: Rect.fromLTWH(0, 0, .12, .5),
      args: {'do': 'rt', 'label': 'Throttle'},
    ),
  ),
  ('Yaw', PadPart(kind: 'slide', at: Rect.fromLTWH(0, 0, .4, .14), args: {'label': 'Yaw'})),
  ('Tilt, vibration, mic', PadPart(kind: 'chips', at: Rect.fromLTWH(0, 0, .35, .12))),
];

const _buttons = <String, String>{
  'a': 'A',
  'b': 'B',
  'x': 'X',
  'y': 'Y',
  'lb': 'LB',
  'rb': 'RB',
  'lt': 'LT',
  'rt': 'RT',
  'lThumb': 'L3',
  'rThumb': 'R3',
  'back': 'Select',
  'start': 'Start',
  'guide': 'Home',
  'dpadUp': 'Up',
  'dpadDown': 'Down',
  'dpadLeft': 'Left',
  'dpadRight': 'Right',
};

/// Moves and sizes every part of a layout with a finger, on a grid.
class LayoutEditScreen extends ConsumerStatefulWidget {
  const LayoutEditScreen({super.key, required this.id});

  final String id;

  @override
  ConsumerState<LayoutEditScreen> createState() => _LayoutEditScreenState();
}

class _LayoutEditScreenState extends ConsumerState<LayoutEditScreen> {
  PadLayout? _l;
  int? _chosen;
  Rect? _from;
  Offset _moved = Offset.zero;

  PadLayout? get _layout =>
      _l ?? ref.read(layoutsProvider).where((l) => l.id == widget.id).firstOrNull;

  void _set(List<PadPart> parts, {String? name}) {
    final l = _layout!;
    setState(() => _l = PadLayout(id: l.id, name: name ?? l.name, parts: parts));
  }

  Rect _px(Rect at, Size s) =>
      Rect.fromLTWH(at.left * s.width, at.top * s.height, at.width * s.width, at.height * s.height);

  Rect _fr(Rect r, Size s) =>
      Rect.fromLTWH(r.left / s.width, r.top / s.height, r.width / s.width, r.height / s.height);

  void _drag(int i, Size canvas, Offset by, {required bool size}) {
    _moved += by;
    final f = _from!;
    final raw = size
        ? Rect.fromLTWH(f.left, f.top, f.width + _moved.dx, f.height + _moved.dy)
        : f.shift(_moved);
    final snapped = PadLayout.snapToGrid(
      Rect.fromLTWH(
        raw.left,
        raw.top,
        raw.width.clamp(44, canvas.width),
        raw.height.clamp(44, canvas.height),
      ),
      canvas,
    );
    final parts = [..._layout!.parts];
    parts[i] = PadPart(kind: parts[i].kind, at: _fr(snapped, canvas), args: parts[i].args);
    _set(parts);
  }

  /// The parts that lie over another one, which would make them hard to hit.
  Set<int> _clashes(Size canvas) {
    final r = _layout!.resolveRects(canvas);
    return {
      for (var i = 0; i < r.length; i++)
        for (var j = 0; j < r.length; j++)
          if (i != j && r[i].deflate(1).overlaps(r[j].deflate(1))) i,
    };
  }

  Future<void> _add() async {
    final part = await showYfSheet<PadPart>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Add', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          Wrap(
            spacing: YfSpace.s,
            runSpacing: YfSpace.s,
            children: [
              for (final (name, part) in _parts)
                InlineButton(label: name, onTap: () => Navigator.of(ctx).pop(part)),
              for (final b in _buttons.entries)
                InlineButton(
                  label: b.value,
                  onTap: () => Navigator.of(ctx).pop(
                    PadPart(
                      kind: 'button',
                      at: const Rect.fromLTWH(0, 0, .13, .15),
                      args: {'do': b.key, 'label': b.value},
                    ),
                  ),
                ),
            ],
          ),
        ],
      ),
    );
    if (part == null) return;
    final at = Rect.fromCenter(
      center: const Offset(.5, .5),
      width: part.at.width,
      height: part.at.height,
    );
    _set([..._layout!.parts, PadPart(kind: part.kind, at: at, args: part.args)]);
    setState(() => _chosen = _layout!.parts.length - 1);
  }

  Future<void> _rename() async {
    final text = TextEditingController(text: _layout!.name);
    final name = await showYfSheet<String>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Name', style: YfType.heading.copyWith(color: ctx.yf.ink)),
          TextField(
            controller: text,
            autofocus: true,
            maxLength: 30,
            decoration: const InputDecoration(counterText: ''),
            onSubmitted: (v) => Navigator.of(ctx).pop(v),
          ),
          YfPrimaryButton(label: 'Done', onTap: () => Navigator.of(ctx).pop(text.text)),
        ],
      ),
    );
    if (name != null && name.trim().isNotEmpty) _set(_layout!.parts, name: name.trim());
  }

  void _save() {
    ref.saveLayout(_layout!);
    context.pop();
  }

  Future<void> _reset() async {
    final own = !builtInLayouts.contains(widget.id);
    final yes = await ask(
      context,
      title: own ? 'Delete this layout?' : 'Go back to the original?',
      detail: own
          ? '${_layout!.name} is gone after this.'
          : 'Your changes to ${_layout!.name} are gone after this.',
      yes: own ? 'Delete' : 'Reset',
      danger: true,
    );
    if (!yes || !mounted) return;
    ref.dropLayout(widget.id);
    if (own) ref.keep('pad.layout', 'gamepad');
    context.pop();
  }

  @override
  Widget build(BuildContext context) {
    ref.watch(layoutsProvider);
    final l = _layout;
    return SidewaysPage(
      child: l == null
          ? const SizedBox.shrink()
          : LayoutBuilder(
              builder: (context, box) {
                final p = context.yf;
                final canvas = box.biggest;
                final rects = l.resolveRects(canvas);
                final bad = _clashes(canvas);
                final i = _chosen;
                return Stack(
                  children: [
                    Positioned.fill(
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: () => setState(() => _chosen = null),
                      ),
                    ),
                    for (final (n, part) in l.parts.indexed)
                      Positioned.fromRect(
                        rect: rects[n],
                        child: Semantics(
                          button: true,
                          label: 'Part: ${part.args['label'] ?? part.kind}',
                          child: GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onTap: () => setState(() => _chosen = n),
                            onPanStart: (_) {
                              _chosen = n;
                              _from = _px(l.parts[n].at, canvas);
                              _moved = Offset.zero;
                            },
                            onPanUpdate: (d) => _drag(n, canvas, d.delta, size: false),
                            child: Container(
                              foregroundDecoration: BoxDecoration(
                                borderRadius: BorderRadius.circular(YfRadii.quiet),
                                border: Border.all(
                                  width: 2,
                                  color: bad.contains(n)
                                      ? p.warn
                                      : n == i
                                      ? p.accentText
                                      : p.line,
                                ),
                              ),
                              child: IgnorePointer(child: PadPartView(part: part)),
                            ),
                          ),
                        ),
                      ),
                    if (i != null && i < rects.length)
                      Positioned(
                        left: (rects[i].right - 26).clamp(0, canvas.width - 44),
                        top: (rects[i].bottom - 26).clamp(0, canvas.height - 44),
                        child: Semantics(
                          label: 'Change the size',
                          child: GestureDetector(
                            behavior: HitTestBehavior.opaque,
                            onPanStart: (_) {
                              _from = _px(l.parts[i].at, canvas);
                              _moved = Offset.zero;
                            },
                            onPanUpdate: (d) => _drag(i, canvas, d.delta, size: true),
                            child: SizedBox.square(
                              dimension: YfSize.minTap,
                              child: Center(
                                child: Container(
                                  width: 26,
                                  height: 26,
                                  decoration: BoxDecoration(
                                    color: p.accent,
                                    shape: BoxShape.circle,
                                  ),
                                  child: Icon(Ph.arrowsOut, size: 16, color: p.onAccent),
                                ),
                              ),
                            ),
                          ),
                        ),
                      ),
                    Align(
                      alignment: Alignment.topCenter,
                      child: FractionallySizedBox(
                        widthFactor: 0.66,
                        child: FittedBox(
                          fit: BoxFit.scaleDown,
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              color: p.raised,
                              borderRadius: BorderRadius.circular(YfRadii.card),
                            ),
                            child: Row(
                              mainAxisSize: MainAxisSize.min,
                              children: [
                                YfIconButton(
                                  icon: Ph.x,
                                  label: 'Leave without saving',
                                  onTap: context.pop,
                                ),
                                YfIconButton(icon: Ph.plus, label: 'Add a part', onTap: _add),
                                YfIconButton(
                                  icon: Ph.trash,
                                  label: 'Take the chosen part away',
                                  onTap: i == null
                                      ? null
                                      : () {
                                          _set([...l.parts]..removeAt(i));
                                          setState(() => _chosen = null);
                                        },
                                ),
                                YfIconButton(
                                  icon: Ph.pencilSimple,
                                  label: 'Rename',
                                  onTap: _rename,
                                ),
                                if (ref.isChanged(widget.id))
                                  YfIconButton(
                                    icon: Ph.arrowCounterClockwise,
                                    label: builtInLayouts.contains(widget.id)
                                        ? 'Back to the original'
                                        : 'Delete this layout',
                                    onTap: _reset,
                                  ),
                                YfIconButton(
                                  icon: Ph.check,
                                  label: 'Save',
                                  filled: true,
                                  onTap: _save,
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
                    if (bad.isNotEmpty)
                      Align(
                        alignment: Alignment.bottomCenter,
                        child: Text(
                          'Red ones lie over each other',
                          style: YfType.small.copyWith(color: p.warn),
                        ),
                      ),
                  ],
                );
              },
            ),
    );
  }
}

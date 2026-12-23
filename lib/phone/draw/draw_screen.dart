import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/phone/screens/screen_view.dart';
import 'package:yfph/core/board.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/screen_touch.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/draw/draw_parts.dart';
import 'package:yfph/phone/screens/screen_parts.dart';
import 'package:yfph/ui/ask_keys.dart';
import 'package:yfph/ui/board_view.dart';
import 'package:yfph/ui/landscape.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/type_bar.dart';

enum _Tab { pad, board, sign }

/// Pen pad, whiteboard and signature (`Draw.png`, always dark).
class DrawScreen extends ConsumerStatefulWidget {
  const DrawScreen({super.key});

  @override
  ConsumerState<DrawScreen> createState() => _DrawScreenState();
}

class _DrawScreenState extends ConsumerState<DrawScreen> {
  late final CoreApi _core;
  late final _board = Board(onChange: _tellBoard);
  final _sign = Board(ratio: 2.6);
  _Tab _tab = _Tab.pad;
  bool _eraser = false;
  bool _penSeen = false;
  bool _shown = false;

  /// On small screens the settings share the room with the pad only when asked for.
  bool _panelOpen = false;
  String _ink = 'ink';
  double _width = 0.004;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) unawaited(ref.startRole(context, RoleId.draw));
    });
  }

  @override
  void dispose() {
    if (_shown) _core.hint('board', const {'do': 'close'});
    unawaited(_core.run(StopRole(_core.now.me.id, RoleId.draw)).catchError((Object _) {}));
    _board.dispose();
    _sign.dispose();
    super.dispose();
  }

  void _tellBoard(Map<String, Object?> c) {
    if (_shown) _core.hint('board', c);
  }

  void _showBoard(bool on) {
    setState(() => _shown = on);
    if (on) {
      for (final c in _board.whole()) {
        _core.hint('board', c);
      }
    } else {
      _core.hint('board', const {'do': 'close'});
    }
  }

  void _sawPen() {
    if (!_penSeen) setState(() => _penSeen = true);
  }

  // The keys at the side.

  List<int> _codes(String id) {
    final main = Hid.main(ref.pcNow?.kind);
    final own = ref.keptNow<Map<String, Object?>>('draw.codes', const {})[id];
    if (own is List) {
      return [
        for (final c in own)
          if (c is num) c.toInt(),
      ];
    }
    return switch (id) {
      'undo' => [main, Hid.of('z')!],
      'redo' => [main, Hid.shift, Hid.of('z')!],
      'pan' => const [Hid.space],
      'zoom' => [main, Hid.of('=')!],
      'zoom_out' => [main, Hid.of('-')!],
      'select' => [Hid.of('m')!],
      _ => const [],
    };
  }

  Future<void> _changeKey(String id, String label) async {
    final got = await askKeys(
      context,
      title: 'Keys for $label',
      label: label,
      codes: _codes(id),
      kind: ref.pcNow?.kind,
    );
    if (got == null || got.codes.isEmpty) return;
    ref.keep('draw.codes', {
      ...ref.keptNow<Map<String, Object?>>('draw.codes', const {}),
      id: got.codes,
    });
  }

  static List<Map<String, Object?>> _asKeys(List<Object?> v) => [
    for (final k in v)
      if (k is Map) k.cast<String, Object?>(),
  ];

  Future<void> _addKey([int? at]) async {
    final own = _asKeys(ref.keptNow('draw.keys', const []));
    final old = at == null ? null : own[at];
    final got = await askKeys(
      context,
      title: at == null ? 'New key' : 'Change this key',
      label: old?.str('label') ?? '',
      codes: [
        if (old?['codes'] case final List<Object?> l)
          for (final c in l)
            if (c is num) c.toInt(),
      ],
      kind: ref.pcNow?.kind,
      canRemove: at != null,
    );
    if (got == null) return;
    final next = {'label': got.label, 'codes': got.codes};
    ref.keep('draw.keys', [
      for (final (i, k) in own.indexed)
        if (i != at) k else if (got.codes.isNotEmpty) next,
      if (at == null) next,
    ]);
  }

  void _press(List<int> codes) => _core.input(ComboInput(codes));

  void _hold(List<int> codes, bool down) {
    for (final c in down ? codes : codes.reversed) {
      _core.input(KeyInput(c, down: down));
    }
  }

  List<Widget> _keys(double size) => switch (_tab) {
    _Tab.pad => [
      SideKey(
        icon: Ph.arrowUUpLeft,
        label: 'Undo',
        size: size,
        onTap: () => _press(_codes('undo')),
        onLongPress: () => _changeKey('undo', 'Undo'),
      ),
      SideKey(
        icon: Ph.arrowUUpRight,
        label: 'Redo',
        size: size,
        onTap: () => _press(_codes('redo')),
        onLongPress: () => _changeKey('redo', 'Redo'),
      ),
      SideKey(
        icon: Ph.hand,
        label: 'Hold to pan',
        size: size,
        onHold: (down) => _hold(_codes('pan'), down),
      ),
      SideKey(
        icon: Ph.magnifyingGlassPlus,
        label: 'Zoom',
        size: size,
        hint: 'Hold to zoom out',
        onTap: () => _press(_codes('zoom')),
        onLongPress: () => _press(_codes('zoom_out')),
      ),
      SideKey(
        icon: Ph.eraser,
        label: 'Eraser',
        size: size,
        on: _eraser,
        onTap: () => setState(() => _eraser = !_eraser),
      ),
      SideKey(
        icon: Ph.selection,
        label: 'Select',
        size: size,
        onTap: () => _press(_codes('select')),
        onLongPress: () => _changeKey('select', 'Select'),
      ),
      for (final (i, k) in _asKeys(ref.kept('draw.keys', const [])).indexed)
        SideKey(
          icon: Ph.keyboard,
          label: k.str('label'),
          size: size,
          onTap: () => _press([
            if (k['codes'] case final List<Object?> l)
              for (final c in l)
                if (c is num) c.toInt(),
          ]),
          onLongPress: () => _addKey(i),
        ),
      SideKey(icon: Ph.plus, label: 'Add key', size: size, onTap: _addKey),
    ],
    final t => [
      for (final b in [if (t == _Tab.board) _board else _sign])
        ListenableBuilder(
          listenable: b,
          builder: (context, _) => Column(
            spacing: YfSpace.cards,
            children: [
              SideKey(
                icon: Ph.arrowUUpLeft,
                label: 'Undo',
                size: size,
                onTap: b.canUndo ? b.undo : null,
              ),
              SideKey(
                icon: Ph.arrowUUpRight,
                label: 'Redo',
                size: size,
                onTap: b.canRedo ? b.redo : null,
              ),
              if (t == _Tab.board)
                SideKey(
                  icon: Ph.eraser,
                  label: 'Eraser',
                  size: size,
                  on: _eraser,
                  onTap: () => setState(() => _eraser = !_eraser),
                ),
              SideKey(
                icon: Ph.trash,
                label: 'Clear',
                size: size,
                onTap: b.isEmpty ? null : b.clear,
              ),
            ],
          ),
        ),
    ],
  };

  Future<void> _save(bool pdf) async {
    final bytes = pdf
        ? _board.pdf(boardInk, paper: boardPaper)
        : await _board.png(boardInk, paper: boardPaper);
    if (!mounted) return;
    await saveBytes(
      context,
      'Whiteboard.${pdf ? 'pdf' : 'png'}',
      bytes,
      mime: pdf ? 'application/pdf' : 'image/png',
    );
  }

  Future<void> _putSignature() async {
    final ok = await tryIt(context, () async {
      final png = await _sign.png(boardInk, tight: true, pixels: 900);
      final file = await sendFile(_core, png);
      await _core.ask('clip.picture', {'file': file, 'paste': true});
    });
    if (ok && mounted) {
      say(context, 'It is in the document on ${ref.pcNow?.name ?? 'your computer'}');
    }
  }

  List<Widget> _panel(BuildContext context) {
    final p = context.yf;
    final v = ref.roleSettings(RoleId.draw);
    void set(Map<String, Object?> patch) => ref.setRole(RoleId.draw, patch);
    final name = ref.pcName;
    switch (_tab) {
      case _Tab.pad:
        final screens = ref.watch(pcScreensProvider).value ?? const PcScreens();
        final win = sourceId(v, 'window');
        final all = v.str('area') == 'all';
        final display = sourceId(v, 'display') ?? '';
        Widget place(IconData icon, String title, String? detail, bool now, VoidCallback tap) =>
            YfRow(
              icon: icon,
              title: title,
              detail: detail,
              trailing: now ? const YfPill('Now', accent: true) : const SizedBox.shrink(),
              onTap: tap,
            );
        return [
          PressureCard(curve: v.num0('curve', 0.35), onChanged: (x) => set({'curve': x})),
          YfCard(
            padding: const EdgeInsets.all(YfSpace.m),
            child: Column(
              spacing: YfSpace.xs,
              children: [
                YfSwitchRow(
                  icon: Ph.handPalm,
                  title: 'Ignore my palm',
                  value: v.yes('palm', or: true),
                  onChanged: (x) => set({'palm': x}),
                ),
                YfSwitchRow(
                  icon: Ph.angle,
                  title: 'Pen tilt',
                  value: v.yes('tilt', or: true),
                  onChanged: (x) => set({'tilt': x}),
                ),
                YfSwitchRow(
                  icon: Ph.cursorClick,
                  title: 'Show the pointer first',
                  value: v.yes('hover', or: true),
                  onChanged: (x) => set({'hover': x}),
                ),
                YfSwitchRow(
                  icon: Ph.monitor,
                  title: 'See the PC here',
                  value: v.yes('show'),
                  onChanged: (x) => set({'show': x}),
                ),
              ],
            ),
          ),
          YfCard(
            padding: const EdgeInsets.all(YfSpace.m),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.xs,
              children: [
                Text('Where it draws', style: YfType.strong.copyWith(color: p.ink)),
                for (final d in screens.displays)
                  place(
                    Ph.monitor,
                    d.yes('main') ? 'Main monitor' : d.str('name'),
                    'Whole screen',
                    !all &&
                        win == null &&
                        (d.str('id') == display || display == '' && d.yes('main')),
                    () => set({'area': '', 'source': displaySource(d.str('id'))}),
                  ),
                if (screens.displays.length > 1)
                  place(Ph.monitor, 'All monitors', null, all, () => set({'area': 'all'})),
                place(
                  Ph.appWindow,
                  'One window',
                  screens.windows.where((w) => w.str('id') == win).firstOrNull?.str('title'),
                  !all && win != null,
                  () async {
                    final got = await pickSource(context, title: 'Draw in');
                    if (got != null) set({'area': '', 'source': got});
                  },
                ),
              ],
            ),
          ),
        ];
      case _Tab.board:
        return [
          PenCard(
            ink: _ink,
            width: _width,
            onInk: (x) => setState(() {
              _ink = x;
              _eraser = false;
            }),
            onWidth: (x) => setState(() => _width = x),
          ),
          YfCard(
            padding: const EdgeInsets.all(YfSpace.m),
            child: YfSwitchRow(
              icon: Ph.monitor,
              title: 'Show it on $name',
              value: _shown,
              onChanged: ref.watch(reachableProvider) == null ? null : _showBoard,
            ),
          ),
          YfCard.rows([
            YfQuietButton(
              icon: Ph.image,
              label: 'Save as a picture',
              onTap: () => unawaited(_save(false)),
            ),
            YfQuietButton(
              icon: Ph.filePdf,
              label: 'Save as PDF',
              onTap: () => unawaited(_save(true)),
            ),
          ]),
        ];
      case _Tab.sign:
        return [
          ListenableBuilder(
            listenable: _sign,
            builder: (context, _) => YfPrimaryButton(
              icon: Ph.signature,
              label: 'Put it in the document',
              onTap: _sign.isEmpty || ref.watch(reachableProvider) == null
                  ? null
                  : () => unawaited(_putSignature()),
            ),
          ),
          YfCard(
            child: Text(
              'It goes where the cursor is on $name: in Word, a PDF editor, a mail.',
              style: YfType.body.copyWith(color: p.inkSoft),
            ),
          ),
        ];
    }
  }

  Widget _middle(BuildContext context) {
    final v = ref.roleSettings(RoleId.draw);
    final palm = v.yes('palm', or: true);
    return switch (_tab) {
      _Tab.pad => _Pad(
        feel: PenFeel(curve: v.num0('curve', 0.35), tilt: v.yes('tilt', or: true), eraser: _eraser),
        fingerDraws: !(palm && _penSeen),
        hover: v.yes('hover', or: true),
        show: v.yes('show'),
        onPen: _sawPen,
      ),
      _Tab.board => _Paper(
        board: _board,
        fingerDraws: !(palm && _penSeen),
        onPen: _sawPen,
        ink: _ink,
        width: _width,
        erases: _eraser,
      ),
      _Tab.sign => _Paper(
        board: _sign,
        fingerDraws: !(palm && _penSeen),
        onPen: _sawPen,
        ink: 'ink',
        width: 0.007,
        erases: false,
        hint: 'Sign here. It lands in the document on ${ref.pcName}.',
      ),
    };
  }

  @override
  Widget build(BuildContext context) {
    final phone = MediaQuery.sizeOf(context).shortestSide < 600;
    return SidewaysPage(
      turn: phone,
      child: LayoutBuilder(
        builder: (context, box) {
          final p = context.yf;
          final roomy = box.maxWidth >= 900 && box.maxHeight >= 560;
          final key = roomy ? 104.0 : 64.0;
          final tabs = YfSegmented<_Tab>(
            values: _Tab.values,
            labels: const ['Pen pad', 'Whiteboard', 'Signature'],
            value: _tab,
            onChanged: (t) => setState(() {
              _tab = t;
              _eraser = false;
            }),
          );
          final problem = ref.myRole(RoleId.draw).problem;
          return Padding(
            padding: EdgeInsets.all(roomy ? YfSpace.l : YfSpace.xs),
            child: Column(
              spacing: roomy ? YfSpace.blocks : YfSpace.xs,
              children: [
                Row(
                  spacing: YfSpace.s,
                  children: [
                    YfIconButton(
                      icon: Ph.arrowLeft,
                      label: 'Back',
                      onTap: () => context.canPop() ? context.pop() : context.go('/home'),
                    ),
                    if (roomy) ...[
                      Text('Drawing tablet', style: YfType.title.copyWith(color: p.ink)),
                      if (_penSeen || ref.watch(coreProvider) is FakeCore)
                        const YfPill('Pen connected', icon: Ph.penNib, accent: true)
                      else
                        const YfPill('Your finger draws', icon: Ph.handPointing),
                      const Spacer(),
                      SizedBox(width: 380, child: tabs),
                    ] else ...[
                      Expanded(child: tabs),
                      YfIconButton(
                        icon: Ph.slidersHorizontal,
                        label: 'Settings of the pen',
                        filled: _panelOpen,
                        onTap: () => setState(() => _panelOpen = !_panelOpen),
                      ),
                    ],
                  ],
                ),
                if (problem != null)
                  Text(problem.message, style: YfType.body.copyWith(color: p.warn)),
                Expanded(
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: roomy ? YfSpace.l : YfSpace.s,
                    children: [
                      SizedBox(
                        width: key,
                        child: SingleChildScrollView(
                          child: Column(spacing: roomy ? 10 : YfSpace.xs, children: _keys(key)),
                        ),
                      ),
                      Expanded(child: _middle(context)),
                      if (roomy || _panelOpen)
                        SizedBox(
                          width: 236,
                          child: SingleChildScrollView(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.stretch,
                              spacing: YfSpace.m,
                              children: _panel(context),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ],
            ),
          );
        },
      ),
    );
  }
}

/// The part that is the pen pad. Its shape is that of the place it draws in.
class _Pad extends ConsumerStatefulWidget {
  const _Pad({
    required this.feel,
    required this.fingerDraws,
    required this.hover,
    required this.show,
    required this.onPen,
  });

  final PenFeel feel;
  final bool fingerDraws;
  final bool hover;
  final bool show;
  final VoidCallback onPen;

  @override
  ConsumerState<_Pad> createState() => _PadState();
}

class _PadState extends ConsumerState<_Pad> with SingleTickerProviderStateMixin {
  late final CoreApi _core = ref.read(coreProvider);
  final _trail = InkTrail();
  late final AnimationController _fade = AnimationController(
    vsync: this,
    duration: const Duration(milliseconds: 1400),
  );
  late final _hand = PictureHand(on: 'draw', send: _send)
    ..onInk = (at, pressure, down) {
      if (down) {
        _trail.add(at, pressure);
      } else {
        _trail.lift();
      }
      if (!_fade.isAnimating) unawaited(_fade.repeat());
    };

  void _send(InputEvent e) {
    if (e is PenInput && !e.down && e.near && !widget.hover) return;
    _core.input(e);
  }

  @override
  void initState() {
    super.initState();
    _fade.addListener(() {
      if (!_trail.age()) _fade.stop();
    });
  }

  @override
  void dispose() {
    _hand.dispose();
    _fade.dispose();
    _trail.dispose();
    super.dispose();
  }

  double _shape() {
    final v = ref.roleSettings(RoleId.draw);
    final s = ref.watch(pcScreensProvider).value ?? const PcScreens();
    double of(Map<String, Object?>? m) =>
        m == null || m.num0('height') == 0 ? 16 / 9 : m.num0('width') / m.num0('height');
    if (v.str('area') == 'all' && s.displays.isNotEmpty) {
      final all = s.displays
          .map((d) => Rect.fromLTWH(d.num0('x'), d.num0('y'), d.num0('width'), d.num0('height')))
          .reduce((a, b) => a.expandToInclude(b));
      return all.height == 0 ? 16 / 9 : all.width / all.height;
    }
    if (sourceId(v, 'window') case final String id) {
      return of(s.windows.where((w) => w.str('id') == id).firstOrNull);
    }
    return of(s.displays.where((d) => d.str('id') == sourceId(v, 'display')).firstOrNull ?? s.main);
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final shape = _shape().clamp(0.4, 4.0);
    return ClipRRect(
      borderRadius: BorderRadius.circular(YfRadii.picture),
      child: ColoredBox(
        color: p.surface,
        child: LayoutBuilder(
          builder: (context, box) {
            final room = Rect.fromLTRB(
              YfSpace.xl,
              YfSpace.xl,
              math.max(YfSpace.xl + 1, box.maxWidth - YfSpace.xl),
              math.max(YfSpace.xl + 1, box.maxHeight - YfSpace.xl),
            );
            final size = applyBoxFit(BoxFit.contain, Size(shape, 1), room.size).destination;
            final at = Alignment.center.inscribe(size, room);
            _hand
              ..rect = at
              ..feel = widget.feel
              ..penOnly = !widget.fingerDraws
              ..fingerDraws = widget.fingerDraws;
            final sample = ref.watch(coreProvider) is FakeCore;
            return Semantics(
              label: 'Pen pad. Draw here, it appears in the app on the computer.',
              child: _hand.listen(
                onAny: () {},
                child: Listener(
                  onPointerHover: (e) => _pen(e),
                  onPointerDown: _pen,
                  child: Stack(
                    fit: StackFit.expand,
                    children: [
                      if (widget.show)
                        Positioned.fromRect(
                          rect: at,
                          child: const ScreenView(role: RoleId.draw, touch: false),
                        ),
                      CustomPaint(
                        painter: PadPainter(
                          trail: _trail,
                          area: at,
                          corner: p.line,
                          ink: p.accent,
                          drawTrail: !widget.show,
                          sample: sample,
                        ),
                      ),
                      if (!widget.show)
                        Positioned(
                          left: YfSpace.xl,
                          right: YfSpace.xl,
                          bottom: math.max(YfSpace.l, box.maxHeight * 0.13),
                          child: IgnorePointer(
                            child: Column(
                              mainAxisSize: MainAxisSize.min,
                              spacing: YfSpace.xs,
                              children: [
                                Text(
                                  'Draw here, it appears in the app on ${ref.pcName}',
                                  textAlign: TextAlign.center,
                                  style: YfType.title.copyWith(color: p.ink),
                                ),
                                if (box.maxHeight > 260)
                                  Text(
                                    'Any drawing, photo or notes app. This is only the pen pad.',
                                    textAlign: TextAlign.center,
                                    style: YfType.body.copyWith(color: p.inkSoft),
                                  ),
                              ],
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),
            );
          },
        ),
      ),
    );
  }

  void _pen(PointerEvent e) {
    if (e.kind == PointerDeviceKind.stylus || e.kind == PointerDeviceKind.invertedStylus) {
      widget.onPen();
    }
  }
}

/// Paper to write on: the whiteboard and the signature.
class _Paper extends StatefulWidget {
  const _Paper({
    required this.board,
    required this.fingerDraws,
    required this.onPen,
    required this.ink,
    required this.width,
    required this.erases,
    this.hint,
  });

  final Board board;
  final bool fingerDraws;
  final VoidCallback onPen;
  final String ink;
  final double width;
  final bool erases;
  final String? hint;

  @override
  State<_Paper> createState() => _PaperState();
}

class _PaperState extends State<_Paper> {
  int? _pointer;
  bool _rubs = false;

  static bool _isPen(PointerEvent e) =>
      e.kind == PointerDeviceKind.stylus || e.kind == PointerDeviceKind.invertedStylus;

  double _force(PointerEvent e) {
    final span = e.pressureMax - e.pressureMin;
    return _isPen(e) && span > 0 ? (e.pressure - e.pressureMin) / span : 0.5;
  }

  @override
  Widget build(BuildContext context) => ClipRRect(
    borderRadius: BorderRadius.circular(YfRadii.picture),
    child: ColoredBox(
      color: boardPaper,
      child: Center(
        child: Semantics(
          label: 'Paper to draw on',
          child: Builder(
            builder: (context) => Listener(
              behavior: HitTestBehavior.opaque,
              onPointerDown: (e) {
                if (_isPen(e)) widget.onPen();
                if (_pointer != null || !(_isPen(e) || widget.fingerDraws)) return;
                _pointer = e.pointer;
                _rubs = widget.erases || e.kind == PointerDeviceKind.invertedStylus;
                final at = _at(context, e);
                _rubs
                    ? widget.board.erase(at, 0.012)
                    : widget.board.begin(widget.ink, widget.width, at, _force(e));
              },
              onPointerMove: (e) {
                if (e.pointer != _pointer) return;
                final at = _at(context, e);
                _rubs ? widget.board.erase(at, 0.012) : widget.board.more(at, _force(e));
              },
              onPointerUp: _lift,
              onPointerCancel: _lift,
              child: Stack(
                alignment: Alignment.bottomCenter,
                children: [
                  BoardView(board: widget.board),
                  if (widget.hint != null)
                    Padding(
                      padding: const EdgeInsets.all(YfSpace.l),
                      child: Text(
                        widget.hint!,
                        textAlign: TextAlign.center,
                        style: YfType.body.copyWith(color: YfBrand.yfph.light.inkSoft),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ),
      ),
    ),
  );

  void _lift(PointerEvent e) {
    if (e.pointer != _pointer) return;
    _pointer = null;
    if (!_rubs) widget.board.end();
  }

  Offset _at(BuildContext context, PointerEvent e) {
    final w = (context.findRenderObject()! as RenderBox).size.width;
    return e.localPosition / w;
  }
}

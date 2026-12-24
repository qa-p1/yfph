import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart' hide TextInput;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/access/scan.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';

typedef _Do = ({String label, IconData? icon, VoidCallback act, bool stay});

/// The whole computer with one or two big buttons, or with switches that act like a keyboard. A
/// light goes from row to row, and a press chooses.
class SwitchesScreen extends ConsumerStatefulWidget {
  const SwitchesScreen({super.key});

  @override
  ConsumerState<SwitchesScreen> createState() => _SwitchesScreenState();
}

enum _Tab { mouse, deck, keys }

class _SwitchesScreenState extends ConsumerState<SwitchesScreen> {
  late final CoreApi _core = ref.read(coreProvider);
  final _scan = Scan([4]);
  final _view = ScrollController();
  final _lit = GlobalKey();
  _Tab _tab = _Tab.mouse;
  String? _folder;
  bool _capital = false;
  bool _holding = false;
  String _typed = '';
  Timer? _clock;

  /// Milliseconds until the light goes on. Null: only by hand.
  int? _speed;

  /// Which way the mouse goes, until the next press.
  Offset? _way;
  Timer? _mouse;
  int _steps = 0;

  bool get _two => ref.roleNow(RoleId.access)['switches'] == 2;

  @override
  void dispose() {
    _clock?.cancel();
    _mouse?.cancel();
    if (_holding) _core.input(const ButtonInput(MouseButton.left, down: false));
    _view.dispose();
    super.dispose();
  }

  void _click(MouseButton b, [int times = 1]) {
    for (var i = 0; i < times; i++) {
      _core
        ..input(ButtonInput(b, down: true))
        ..input(ButtonInput(b, down: false));
    }
  }

  void _go(Offset way) {
    _steps = 0;
    _mouse?.cancel();
    setState(() => _way = way);
    final speed = (ref.roleNow(RoleId.access)['speed'] as num? ?? .35).toDouble();
    _mouse = Timer.periodic(const Duration(milliseconds: 16), (_) {
      // Slow at first, so that a small way is possible as well.
      final v = math.min(1.2 + _steps++ * .06, 3 + 22 * speed);
      _core.input(MoveInput(way.dx * v, way.dy * v));
    });
  }

  void _halt() {
    _mouse?.cancel();
    _mouse = null;
    setState(() => _way = null);
  }

  void _type(String s) {
    _core.input(TextInput(s));
    setState(() {
      _typed += s;
      _capital = false;
    });
  }

  void _show(_Tab t) => setState(() {
    _tab = t;
    _folder = null;
    _scan.restart(null, 1);
  });

  static const _letters = ['abcdef', 'ghijkl', 'mnopqr', 'stuvwx', 'yz.,?!'];
  static const _digits = ['01234', '56789'];

  List<List<_Do>> _rows() {
    _Do one(String label, IconData? icon, VoidCallback act, {bool stay = false}) =>
        (label: label, icon: icon, act: act, stay: stay);
    final mac = ref.pcNow?.kind == DeviceKind.macos;
    return [
      [
        one('Mouse', Ph.cursor, () => _show(_Tab.mouse)),
        one('Deck', Ph.squaresFour, () => _show(_Tab.deck)),
        one('Keys', Ph.keyboard, () => _show(_Tab.keys)),
        one('Leave', Ph.x, _leave),
      ],
      ...switch (_tab) {
        _Tab.mouse => [
          [
            one('Up', Ph.arrowUp, () => _go(const Offset(0, -1)), stay: true),
            one('Down', Ph.arrowDown, () => _go(const Offset(0, 1)), stay: true),
            one('Left', Ph.arrowLeft, () => _go(const Offset(-1, 0)), stay: true),
            one('Right', Ph.arrowRight, () => _go(const Offset(1, 0)), stay: true),
          ],
          [
            one('Click', Ph.cursorClick, () => _click(MouseButton.left)),
            one('Twice', Ph.cursorClick, () => _click(MouseButton.left, 2)),
            one('Menu', Ph.list, () => _click(MouseButton.right)),
            one(_holding ? 'Drop' : 'Hold', _holding ? Ph.hand : Ph.handGrabbing, () {
              setState(() => _holding = !_holding);
              _core.input(ButtonInput(MouseButton.left, down: _holding));
            }),
          ],
          [
            one(
              'Scroll down',
              Ph.caretDoubleDown,
              () => _core.input(const ScrollInput(0, -240)),
              stay: true,
            ),
            one(
              'Scroll up',
              Ph.caretDoubleUp,
              () => _core.input(const ScrollInput(0, 240)),
              stay: true,
            ),
            one('Back', Ph.arrowUDownLeft, () => _core.input(ComboInput(goBack(mac: mac)))),
          ],
        ],
        _Tab.deck => _deck(),
        _Tab.keys => [
          for (final r in _letters)
            [
              for (final c in r.split(''))
                one(_capital ? c.toUpperCase() : c, null, () {
                  _type(_capital ? c.toUpperCase() : c);
                }),
            ],
          [
            one('Space', null, () => _type(' ')),
            one('Delete', Ph.backspace, () {
              _core.input(const TextInput('', back: 1));
              if (_typed.isNotEmpty) {
                setState(() => _typed = _typed.characters.skipLast(1).toString());
              }
            }, stay: true),
            one('Enter', Ph.arrowElbowDownLeft, () {
              _core.input(const ComboInput([Hid.enter]));
              setState(() => _typed = '');
            }),
            one('Capital', Ph.arrowFatUp, () => setState(() => _capital = !_capital)),
          ],
          for (final r in _digits) [for (final c in r.split('')) one(c, null, () => _type(c))],
        ],
      },
    ];
  }

  List<List<_Do>> _deck() {
    final pages = ref.read(coreProvider).now.deck.pages;
    final folder = [for (final p in pages) ...p.buttons]
        .where((b) => b.id == _folder && b.folder != null)
        .firstOrNull;
    final all = folder?.folder ?? [for (final p in pages) ...p.buttons];
    final row = [
      for (final b in all)
        (
          label: b.label.isEmpty ? 'Button' : b.label,
          icon: iconByName(b.icon) as IconData?,
          act: () {
            if (b.folder != null) {
              setState(() => _folder = b.id);
              _scan.restart(null, 1);
              return;
            }
            unawaited(
              tryIt(
                context,
                () => _core.ask(
                  'deck.do',
                  {'id': b.id, 'long': false},
                  '',
                  const Duration(minutes: 5),
                ),
              ),
            );
          },
          stay: false,
        ),
    ];
    return [
      if (folder != null)
        [(label: 'All buttons', icon: Ph.arrowLeft, act: () => _show(_Tab.deck), stay: false)],
      for (var i = 0; i < row.length; i += 3) row.sublist(i, math.min(i + 3, row.length)),
    ];
  }

  void _leave() {
    ref.setRole(RoleId.access, {'switch': false});
    if (context.canPop()) {
      context.pop();
    } else {
      context.go('/home');
    }
  }

  /// The one big button, or a switch.
  void _press() {
    if (_way != null) return _halt();
    final rows = _rows();
    _scan.rows = [for (final r in rows) r.length];
    final got = _scan.pick();
    if (got != null) {
      final it = rows[got.$1][got.$2];
      final at = _scan.row;
      it.act();
      // What is often wanted again stays under the light.
      if (it.stay) {
        _scan.item = got.$2;
      } else if (got.$1 != 0) {
        _scan.restart(null, _tab == _Tab.mouse ? at : 1);
      }
    }
    _restartClock();
    if (mounted) setState(() {});
  }

  void _next() {
    if (_way != null) return;
    setState(_scan.next);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final at = _lit.currentContext;
      if (at != null) {
        unawaited(
          Scrollable.ensureVisible(at, alignment: .5, duration: const Duration(milliseconds: 160)),
        );
      }
    });
  }

  void _restartClock() {
    _clock?.cancel();
    final every = _speed;
    if (every == null) return;
    _clock = Timer.periodic(Duration(milliseconds: every), (_) => _next());
  }

  /// Bluetooth switches act like a keyboard, most of them with space and enter.
  KeyEventResult _onKey(FocusNode _, KeyEvent e) {
    final k = e.logicalKey;
    final choose = {
      LogicalKeyboardKey.enter,
      LogicalKeyboardKey.numpadEnter,
      LogicalKeyboardKey.select,
    }.contains(k);
    final next = {
      LogicalKeyboardKey.space,
      LogicalKeyboardKey.tab,
      LogicalKeyboardKey.arrowRight,
      LogicalKeyboardKey.arrowDown,
    }.contains(k);
    if (!choose && !next) return KeyEventResult.ignored;
    // A finger that rests on the switch counts once.
    if (e is KeyDownEvent) _two && next ? _next() : _press();
    return KeyEventResult.handled;
  }

  Future<void> _setUp() async {
    _clock?.cancel();
    await showYfSheet<void>(context, builder: (_) => const SwitchSetup());
    if (mounted) setState(() {});
  }

  @override
  Widget build(BuildContext context) => DarkPage(builder: _page);

  Widget _page(BuildContext context) {
    final p = context.yf;
    final set = ref.roleSettings(RoleId.access);
    final two = set['switches'] == 2;
    final every = two ? null : (set['every'] as num? ?? 1200).round();
    ref.watch(stateProvider);
    if (every != _speed) {
      _speed = every;
      WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _restartClock() : null);
    }
    final rows = _rows();
    _scan.rows = [for (final r in rows) r.length];
    if (_scan.row >= rows.length) _scan.restart();
    final pc = ref.watch(reachableProvider);

    return Focus(
      autofocus: true,
      onKeyEvent: _onKey,
      child: Scaffold(
        backgroundColor: p.bg,
        body: SafeArea(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(YfSpace.l, YfSpace.s, YfSpace.s, YfSpace.s),
                child: Row(
                  children: [
                    Expanded(
                      child: Text(
                        pc == null
                            ? 'No computer is connected'
                            : _way != null
                            ? 'Press to stop'
                            : _typed.isNotEmpty
                            ? _typed.characters.takeLast(40).toString()
                            : ref.pcName,
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                        style: YfType.title.copyWith(color: p.ink),
                      ),
                    ),
                    YfIconButton(
                      icon: Ph.gear,
                      label: 'Set up the switches',
                      onTap: () => unawaited(_setUp()),
                    ),
                  ],
                ),
              ),
              Expanded(
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: two ? null : _press,
                  child: ListView(
                    controller: _view,
                    padding: const EdgeInsets.symmetric(horizontal: YfSpace.l),
                    children: [
                      for (final (i, r) in rows.indexed)
                        Padding(
                          key: i == _scan.row ? _lit : null,
                          padding: const EdgeInsets.only(bottom: YfSpace.s),
                          child: _Row(
                            row: r,
                            lit: i == _scan.row && _way == null,
                            item: i == _scan.row ? _scan.item : null,
                            chosen: i == 0 ? _tab.index : null,
                          ),
                        ),
                    ],
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.all(YfSpace.l),
                child: SizedBox(
                  height: (MediaQuery.sizeOf(context).height * .2).clamp(96, 200),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: YfSpace.m,
                    children: [
                      if (two)
                        Expanded(
                          child: _Big(label: 'Next', icon: Ph.arrowRight, onTap: _next),
                        ),
                      Expanded(
                        child: _Big(
                          label: _way != null ? 'Stop' : 'Choose',
                          icon: _way != null ? Ph.stop : Ph.check,
                          main: true,
                          onTap: _press,
                        ),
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
  }
}

class _Row extends StatelessWidget {
  const _Row({required this.row, required this.lit, required this.item, this.chosen});

  final List<_Do> row;
  final bool lit;
  final int? item;
  final int? chosen;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return AnimatedContainer(
      duration: const Duration(milliseconds: 100),
      padding: const EdgeInsets.all(YfSpace.xs),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(YfRadii.card),
        color: lit ? p.accentSoft : p.surface,
        border: Border.all(color: lit && item == null ? p.accent : p.surface, width: 3),
      ),
      child: Row(
        spacing: YfSpace.xs,
        children: [
          for (final (i, d) in row.indexed)
            Expanded(
              child: AnimatedContainer(
                duration: const Duration(milliseconds: 100),
                constraints: const BoxConstraints(minHeight: 64),
                alignment: Alignment.center,
                padding: const EdgeInsets.all(YfSpace.xs),
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(YfRadii.quiet),
                  color: lit && item == i
                      ? p.accent
                      : chosen == i
                      ? p.raised
                      : null,
                ),
                child: _face(context, d, lit && item == i ? p.onAccent : p.ink),
              ),
            ),
        ],
      ),
    );
  }

  Widget _face(BuildContext context, _Do d, Color ink) => d.icon == null
      ? Text(d.label, maxLines: 1, style: YfType.heading.copyWith(color: ink))
      : Column(
          mainAxisSize: MainAxisSize.min,
          spacing: YfSpace.xs,
          children: [
            Icon(d.icon, size: 24, color: ink),
            Text(
              d.label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: YfType.small.copyWith(color: ink),
            ),
          ],
        );
}

class _Big extends StatelessWidget {
  const _Big({required this.label, required this.icon, required this.onTap, this.main = false});

  final String label;
  final IconData icon;
  final VoidCallback onTap;
  final bool main;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final ink = main ? p.onAccent : p.ink;
    return YfPress(
      radius: YfRadii.picture,
      color: main ? p.accent : p.raised,
      haptic: true,
      onTap: onTap,
      child: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: YfSpace.s,
          children: [
            Icon(icon, size: 36, color: ink),
            Text(label, style: YfType.headline.copyWith(color: ink)),
          ],
        ),
      ),
    );
  }
}

/// One or two switches, and how fast the light goes.
class SwitchSetup extends ConsumerWidget {
  const SwitchSetup({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final set = ref.roleSettings(RoleId.access);
    final two = set['switches'] == 2;
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Switches', style: YfType.heading.copyWith(color: p.ink)),
        YfSegmented<bool>(
          values: const [false, true],
          labels: const ['One button', 'Two buttons'],
          value: two,
          onChanged: (v) => ref.setRole(RoleId.access, {'switches': v ? 2 : 1}),
        ),
        Text(
          two
              ? 'One goes on to the next, the other chooses. A Bluetooth switch does the same with '
                    'space and enter.'
              : 'The light goes on by itself. Touch anywhere to choose, or press a Bluetooth switch.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
        if (!two)
          LiveSlider(
            label: 'Next after',
            value: (set['every'] as num? ?? 1200).toDouble(),
            min: 500,
            max: 4000,
            unit: 'ms',
            onChanged: (v) => ref.setRole(RoleId.access, {'every': (v / 100).round() * 100}),
          ),
      ],
    );
  }
}

/// "Back" in a browser or a folder.
List<int> goBack({required bool mac}) => mac ? const [Hid.win, 0x2F] : const [Hid.alt, Hid.left];

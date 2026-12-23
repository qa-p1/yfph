import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/services.dart' hide TextInput;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/jog_wheel.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/shortcuts.dart';
import 'package:yfph/ui/parts.dart';

/// A big wheel for video editors, with the keys of the editor in front (`Jog.png`, always dark).
class JogScreen extends ConsumerStatefulWidget {
  const JogScreen({super.key});

  @override
  ConsumerState<JogScreen> createState() => _JogScreenState();
}

class _JogScreenState extends ConsumerState<JogScreen> {
  late final CoreApi _core = ref.read(coreProvider);
  final _wheel = JogWheelMath();
  String _mode = 'frame';
  double _angle = -0.7;
  double? _lastAngle;
  DateTime _lastTime = DateTime.now();

  /// Steps since the wheel was touched last.
  int _turned = 0;

  /// −3 to 3: how fast the film runs in shuttle.
  int _speed = 0;
  double _pulled = 0;

  Map<String, List<int>> _keys = const {};

  void _press(String action, [int times = 1]) {
    final codes = _keys[action];
    if (codes == null) return;
    for (var i = 0; i < times; i++) {
      _core.input(ComboInput(codes));
    }
  }

  void _start(Offset at, Size box) {
    _lastAngle = null;
    _wheel.reset();
    _pulled = 0;
    setState(() => _turned = 0);
    _spin(at, box);
  }

  void _spin(Offset at, Size box) {
    final off = at - box.center(Offset.zero);
    final angle = math.atan2(off.dy, off.dx);
    final now = DateTime.now();
    final last = _lastAngle;
    final took = now.difference(_lastTime);
    _lastAngle = angle;
    _lastTime = now;
    if (last == null) return;
    var by = angle - last;
    if (by > math.pi) by -= 2 * math.pi;
    if (by < -math.pi) by += 2 * math.pi;
    final deg = by * 180 / math.pi;
    setState(() => _angle += by);
    if (_mode == 'shuttle') {
      _pulled += deg;
      return _shuttle((_pulled / 40).truncate().clamp(-3, 3));
    }
    final steps = _wheel.feed(deltaDegrees: deg, dt: took);
    if (steps == 0) return;
    unawaited(HapticFeedback.selectionClick());
    setState(() => _turned += steps);
    _press('${_mode}_${steps > 0 ? 'fwd' : 'back'}', steps.abs());
  }

  /// Editors go faster with each press of the same key, so a new speed starts from a stop.
  void _shuttle(int speed) {
    if (speed == _speed) return;
    unawaited(HapticFeedback.selectionClick());
    final sameWay = speed.sign == _speed.sign && speed.abs() > _speed.abs();
    if (!sameWay) _press('shuttle_stop');
    final more = sameWay ? speed.abs() - _speed.abs() : speed.abs();
    _press(speed > 0 ? 'shuttle_fwd' : 'shuttle_rev', more);
    setState(() => _speed = speed);
  }

  void _end() {
    _lastAngle = null;
    if (_mode == 'shuttle') _shuttle(0);
  }

  static const _editors = ['davinci', 'premiere', 'finalcut', 'kdenlive', 'shotcut'];
  static const _actions = [
    'mark_in',
    'mark_out',
    'cut',
    'play_pause',
    'ripple',
    'undo',
    'zoom_in',
    'zoom_out',
    'gain',
    'export',
    'save',
  ];

  Future<void> _pick(ShortcutBook book, DeviceKind? kind) => showYfSheet<void>(
    context,
    builder: (context) => Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      spacing: YfSpace.m,
      children: [
        Text('Your video editor', style: YfType.heading.copyWith(color: context.yf.ink)),
        YfCard.rows([
          for (final id in _editors)
            if (book.byId(id) case final a? when a.on(kind).isNotEmpty)
              YfRow(
                icon: Ph.filmStrip,
                title: a.name,
                onTap: () {
                  ref.keep('jog.app', id);
                  Navigator.of(context).pop();
                },
              ),
        ]),
        Text(
          'The one in front is used by itself. This is for when yfph does not know it.',
          style: YfType.caption.copyWith(color: context.yf.inkSoft),
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final live = ref.live;
    final pc = live.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final book = ref.watch(shortcutBookProvider).value;
    final front = book?.inFront(live.computer);
    final isEditor = front != null && _editors.contains(front.id);
    final app = isEditor ? front : book?.byId(ref.kept('jog.app', 'davinci'));
    _keys = app?.on(pc?.kind) ?? const {};
    final jump = app?.jump;

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final moved = switch (_mode) {
            'shuttle' when _speed == 0 => 'Turn to run',
            'shuttle' => '${_speed.abs()}× ${_speed > 0 ? 'forward' : 'back'}',
            _ when _turned == 0 => 'Turn to move',
            'frame' => '${_turned > 0 ? '+' : '−'}${_turned.abs()} frames',
            _ when jump != null => '${_turned > 0 ? '+' : '−'}${_turned.abs()} × $jump',
            _ => '${_turned > 0 ? '+' : '−'}${_turned.abs()} s',
          };
          return YfPage(
            title: 'Jog wheel',
            actions: [
              if (app != null)
                InlineButton(label: app.name, onPage: true, onTap: () => _pick(book!, pc?.kind)),
            ],
            children: [
              YfCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  spacing: YfSpace.xs,
                  children: [
                    Text('Playhead', style: YfType.caption.copyWith(color: p.inkSoft)),
                    FittedBox(
                      fit: BoxFit.scaleDown,
                      child: Text(
                        moved,
                        style: YfType.display.copyWith(
                          color: p.ink,
                          fontFeatures: const [FontFeature.tabularFigures()],
                        ),
                      ),
                    ),
                    if (!isEditor)
                      Text(
                        pc == null
                            ? 'Not connected to a computer.'
                            : 'Bring ${app?.name ?? 'your editor'} to the front on ${pc.name}.',
                        style: YfType.caption.copyWith(color: p.inkSoft),
                      ),
                  ],
                ),
              ),
              Center(
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 320, maxHeight: 320),
                  child: AspectRatio(
                    aspectRatio: 1,
                    child: LayoutBuilder(
                      builder: (context, c) => Semantics(
                        slider: true,
                        label: 'Jog wheel',
                        value: moved,
                        increasedValue: 'Forward',
                        decreasedValue: 'Back',
                        onIncrease: () => _press('frame_fwd'),
                        onDecrease: () => _press('frame_back'),
                        child: GestureDetector(
                          key: const ValueKey('jog_wheel'),
                          onPanStart: (d) => _start(d.localPosition, c.biggest),
                          onPanUpdate: (d) => _spin(d.localPosition, c.biggest),
                          onPanEnd: (_) => _end(),
                          onPanCancel: _end,
                          child: CustomPaint(
                            size: c.biggest,
                            painter: _JogDialPainter(
                              angle: _angle,
                              outer: p.surface,
                              inner: p.raised,
                              center: p.bg,
                              tick: p.inkFaint,
                              dimple: p.accent,
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
              YfSegmented<String>(
                values: const ['frame', 'second', 'shuttle'],
                labels: ['Frame', jump ?? 'Second', 'Shuttle'],
                value: _mode,
                onChanged: (v) => setState(() {
                  _mode = v;
                  _turned = 0;
                }),
              ),
              ShortcutTiles(
                most: 12,
                keys: {for (final a in _actions) a: ?_keys[a]},
                onTap: (codes) => _core.input(ComboInput(codes)),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _JogDialPainter extends CustomPainter {
  _JogDialPainter({
    required this.angle,
    required this.outer,
    required this.inner,
    required this.center,
    required this.tick,
    required this.dimple,
  });

  final double angle;
  final Color outer;
  final Color inner;
  final Color center;
  final Color tick;
  final Color dimple;

  @override
  void paint(Canvas canvas, Size size) {
    final c = Offset(size.width / 2, size.height / 2);
    final r = size.width / 2;
    canvas.drawCircle(c, r, Paint()..color = outer);

    // 48 perimeter detent ticks (7.5 deg spacing; haptic tick every 15 deg)
    final tickPaint = Paint()
      ..color = tick
      ..strokeWidth = 2
      ..strokeCap = StrokeCap.round;
    for (var i = 0; i < 48; i++) {
      final a = (i / 48) * 2 * math.pi;
      final p1 = Offset(c.dx + math.cos(a) * (r - 12), c.dy + math.sin(a) * (r - 12));
      final p2 = Offset(c.dx + math.cos(a) * (r - 4), c.dy + math.sin(a) * (r - 4));
      canvas.drawLine(p1, p2, tickPaint);
    }

    canvas.drawCircle(c, r * 0.74, Paint()..color = inner);
    canvas.drawCircle(c, r * 0.28, Paint()..color = center);

    // Finger dimple orbiting at current wheel angle
    final dx = c.dx + math.cos(angle) * (r * 0.50);
    final dy = c.dy + math.sin(angle) * (r * 0.50);
    canvas.drawCircle(Offset(dx, dy), r * 0.16, Paint()..color = dimple);
  }

  @override
  bool shouldRepaint(covariant _JogDialPainter old) => old.angle != angle;
}

import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/jog_wheel.dart';
import 'package:yfph/core/models.dart';

/// Editing Jog wheel screen (`Jog.png`, always dark, K3).
class JogScreen extends ConsumerStatefulWidget {
  const JogScreen({super.key});

  @override
  ConsumerState<JogScreen> createState() => _JogScreenState();
}

class _JogScreenState extends ConsumerState<JogScreen> {
  final _math = JogWheelMath();
  String _mode = 'frame';
  double _wheelAngle = -0.7;
  double? _lastPointerAngle;
  DateTime _lastTime = DateTime.now();
  int _frames = 12 * 30 + 48; // displays 00:12:48 initially

  String get _timecode {
    final total = _frames.clamp(0, 359999);
    final mins = (total ~/ 1800).toString().padLeft(2, '0');
    final secs = ((total % 1800) ~/ 30).toString().padLeft(2, '0');
    final f = (total % 30).toString().padLeft(2, '0');
    return '$mins:$secs:$f';
  }

  void _onSpin(Offset local, Size size) {
    final center = Offset(size.width / 2, size.height / 2);
    final angle = math.atan2(local.dy - center.dy, local.dx - center.dx);
    final now = DateTime.now();
    if (_lastPointerAngle != null) {
      var deltaRad = angle - _lastPointerAngle!;
      if (deltaRad > math.pi) deltaRad -= 2 * math.pi;
      if (deltaRad < -math.pi) deltaRad += 2 * math.pi;
      final deg = deltaRad * (180.0 / math.pi);
      final steps = _math.feed(deltaDegrees: deg, dt: now.difference(_lastTime));
      setState(() {
        _wheelAngle += deltaRad;
        if (steps != 0) {
          final scale = _mode == 'frame'
              ? 1
              : _mode == 'second'
              ? 30
              : 60;
          _frames = (_frames + steps * scale).clamp(0, 359999);
        }
      });
      if (steps != 0) {
        final core = ref.read(coreProvider);
        core.input(ScrollInput(steps.toDouble(), 0));
      }
    }
    _lastPointerAngle = angle;
    _lastTime = now;
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final frontApp = state.computer?.frontAppName ?? 'Video editor';

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          const actions = <(String, IconData, String)>[
            ('Mark in', Ph.bracketsSquare, 'jog_mark_in'),
            ('Cut', Ph.scissors, 'jog_cut'),
            ('Play', Ph.play, 'jog_play'),
            ('Ripple', Ph.trash, 'jog_ripple'),
            ('Undo', Ph.arrowUUpLeft, 'jog_undo'),
            ('Zoom', Ph.magnifyingGlassPlus, 'jog_zoom'),
            ('Gain', Ph.speakerHigh, 'jog_gain'),
            ('Export', Ph.export, 'jog_export'),
          ];

          return YfPage(
            title: 'Jog wheel',
            actions: [YfPill(frontApp, accent: true)],
            children: [
              // Playhead timecode + timeline strip
              YfCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  spacing: YfSpace.m,
                  children: [
                    Text('Playhead', style: YfType.caption.copyWith(color: p.inkSoft)),
                    Text(
                      _timecode,
                      style: YfType.display.copyWith(
                        color: p.ink,
                        fontFeatures: const [FontFeature.tabularFigures()],
                      ),
                    ),
                    SizedBox(
                      height: 36,
                      child: Row(
                        spacing: YfSpace.xs,
                        children: [
                          Expanded(flex: 2, child: _ClipBlock(YfSwatch.cobalt.color)),
                          Expanded(flex: 1, child: _ClipBlock(YfSwatch.pine.color)),
                          Expanded(flex: 3, child: _ClipBlock(YfSwatch.plum.color)),
                          Expanded(flex: 1, child: _ClipBlock(YfSwatch.brick.color)),
                          Expanded(flex: 2, child: _ClipBlock(YfSwatch.cobalt.color)),
                        ],
                      ),
                    ),
                  ],
                ),
              ),

              // Rotary Jog Dial
              Center(
                child: Semantics(
                  slider: true,
                  label: 'Jog wheel dial, playhead $_timecode',
                  child: GestureDetector(
                    onPanStart: (d) {
                      _lastPointerAngle = null;
                      _onSpin(d.localPosition, const Size(240, 240));
                    },
                    onPanUpdate: (d) => _onSpin(d.localPosition, const Size(240, 240)),
                    onPanEnd: (_) => _lastPointerAngle = null,
                    child: SizedBox(
                      width: 240,
                      height: 240,
                      child: CustomPaint(
                        painter: _JogDialPainter(
                          angle: _wheelAngle,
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

              YfSegmented<String>(
                values: const ['frame', 'second', 'shuttle'],
                labels: const ['Frame', 'Second', 'Shuttle'],
                value: _mode,
                onChanged: (v) => setState(() => _mode = v),
              ),

              GridView.count(
                crossAxisCount: 4,
                mainAxisSpacing: YfSpace.s,
                crossAxisSpacing: YfSpace.s,
                childAspectRatio: 0.95,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  for (final act in actions)
                    YfPress(
                      onTap: () {
                        if (act.$3 == 'jog_play') {
                          core.input(const MediaInput(MediaKey.play));
                        } else {
                          core.run(RunButton(act.$3));
                        }
                      },
                      color: p.surface,
                      radius: YfRadii.quiet,
                      label: act.$1,
                      child: MediaQuery.withClampedTextScaling(
                        maxScaleFactor: 1.1,
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          spacing: YfSpace.xs,
                          children: [
                            Icon(act.$2, size: 22, color: p.accent),
                            Text(
                              act.$1,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: YfType.small.copyWith(color: p.ink),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
            ],
          );
        },
      ),
    );
  }
}

class _ClipBlock extends StatelessWidget {
  const _ClipBlock(this.color);
  final Color color;

  @override
  Widget build(BuildContext context) => Container(
    decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(YfRadii.pill)),
  );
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

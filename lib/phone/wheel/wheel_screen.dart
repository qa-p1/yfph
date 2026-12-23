import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// Tilt steering wheel, pedals, and gear shifter screen (`Wheel.png`, always dark, G2).
class WheelScreen extends ConsumerStatefulWidget {
  const WheelScreen({super.key});

  @override
  ConsumerState<WheelScreen> createState() => _WheelScreenState();
}

class _WheelScreenState extends ConsumerState<WheelScreen> {
  double _steerDeg = 18;
  double _clutch = 0.0;
  double _brake = 0.14;
  double _gas = 0.72;
  int _gear = 4;

  void _sync() {
    final core = ref.read(coreProvider);
    core.run(
      ChangeRole(core.now.me.id, RoleId.gamepad, {
        'steer': (_steerDeg / 45.0).clamp(-1.0, 1.0),
        'gas': _gas,
        'brake': _brake,
        'clutch': _clutch,
        'gear': _gear,
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final dirText = _steerDeg.abs() < 1
              ? 'Straight'
              : _steerDeg > 0
              ? '${_steerDeg.round()}° right'
              : '${_steerDeg.abs().round()}° left';

          final wheelWidget = Column(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.s,
            children: [
              GestureDetector(
                onHorizontalDragUpdate: (d) {
                  setState(() => _steerDeg = (_steerDeg + d.delta.dx * 0.5).clamp(-90.0, 90.0));
                  _sync();
                },
                onDoubleTap: () {
                  setState(() => _steerDeg = 0);
                  _sync();
                },
                child: SizedBox(
                  width: 176,
                  height: 176,
                  child: CustomPaint(
                    painter: _SteeringWheelPainter(
                      angleRad: _steerDeg * math.pi / 180.0,
                      rim: p.ink,
                      accent: p.accent,
                      hub: p.surface,
                    ),
                  ),
                ),
              ),
              Text('Tilt to steer', style: YfType.caption.copyWith(color: p.inkSoft)),
              Text(dirText, style: YfType.strong.copyWith(color: p.ink)),
            ],
          );

          final centerButtons = Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.s,
            children: [
              YfQuietButton(icon: Ph.hand, label: 'Handbrake', onPage: true, onTap: _sync),
              YfQuietButton(icon: Ph.videoCamera, label: 'Camera', onPage: true, onTap: _sync),
              YfQuietButton(icon: Ph.megaphone, label: 'Horn', onPage: true, onTap: _sync),
            ],
          );

          final pedals = Column(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.m,
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.center,
                spacing: YfSpace.s,
                children: [
                  _PedalBar(
                    label: 'Clutch',
                    value: _clutch,
                    fill: p.raised,
                    onChanged: (v) {
                      setState(() => _clutch = v);
                      _sync();
                    },
                  ),
                  _PedalBar(
                    label: 'Brake',
                    value: _brake,
                    fill: YfSwatch.brick.color,
                    onChanged: (v) {
                      setState(() => _brake = v);
                      _sync();
                    },
                  ),
                  _PedalBar(
                    label: 'Gas',
                    value: _gas,
                    fill: YfSwatch.cobalt.color,
                    onChanged: (v) {
                      setState(() => _gas = v);
                      _sync();
                    },
                  ),
                ],
              ),
              Row(
                mainAxisAlignment: MainAxisAlignment.center,
                spacing: YfSpace.m,
                children: [
                  YfIconButton(
                    icon: Ph.minus,
                    label: 'Shift down',
                    color: p.surface,
                    onTap: () {
                      setState(() => _gear = (_gear - 1).clamp(1, 6));
                      _sync();
                    },
                  ),
                  Text('$_gear', style: YfType.headline.copyWith(color: p.ink)),
                  YfIconButton(
                    icon: Ph.plus,
                    label: 'Shift up',
                    color: p.surface,
                    onTap: () {
                      setState(() => _gear = (_gear + 1).clamp(1, 6));
                      _sync();
                    },
                  ),
                ],
              ),
            ],
          );

          return Scaffold(
            backgroundColor: p.bg,
            body: SafeArea(
              child: LayoutBuilder(
                builder: (context, box) {
                  final wide = box.maxWidth >= 560;
                  return SingleChildScrollView(
                    padding: const EdgeInsets.all(YfSpace.m),
                    child: Column(
                      spacing: YfSpace.m,
                      children: [
                        Row(
                          mainAxisAlignment: MainAxisAlignment.center,
                          spacing: YfSpace.m,
                          children: [
                            YfIconButton(
                              icon: Ph.x,
                              label: 'Close steering wheel',
                              onTap: () {
                                if (Navigator.of(context).canPop()) Navigator.of(context).pop();
                              },
                            ),
                            Text('Steering wheel', style: YfType.strong.copyWith(color: p.ink)),
                            YfIconButton(
                              icon: Ph.slidersHorizontal,
                              label: 'Game layouts',
                              onTap: () => context.push('/layouts'),
                            ),
                          ],
                        ),
                        if (wide)
                          Row(
                            mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                            crossAxisAlignment: CrossAxisAlignment.center,
                            children: [
                              wheelWidget,
                              SizedBox(width: 150, child: centerButtons),
                              pedals,
                            ],
                          )
                        else
                          Column(
                            spacing: YfSpace.l,
                            children: [wheelWidget, pedals, centerButtons],
                          ),
                      ],
                    ),
                  );
                },
              ),
            ),
          );
        },
      ),
    );
  }
}

class _PedalBar extends StatelessWidget {
  const _PedalBar({
    required this.label,
    required this.value,
    required this.fill,
    required this.onChanged,
  });

  final String label;
  final double value;
  final Color fill;
  final ValueChanged<double> onChanged;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      slider: true,
      label: '$label pedal ${(value * 100).round()}%',
      child: GestureDetector(
        onVerticalDragUpdate: (d) => onChanged((value - d.delta.dy / 160).clamp(0.0, 1.0)),
        onTapDown: (d) => onChanged((1.0 - d.localPosition.dy / 160).clamp(0.0, 1.0)),
        child: Container(
          width: 72,
          height: 164,
          decoration: BoxDecoration(
            color: p.surface,
            borderRadius: BorderRadius.circular(YfRadii.card),
          ),
          clipBehavior: Clip.antiAlias,
          child: Stack(
            alignment: Alignment.bottomCenter,
            children: [
              FractionallySizedBox(
                heightFactor: value.clamp(0.0, 1.0),
                widthFactor: 1.0,
                child: ColoredBox(color: fill),
              ),
              Padding(
                padding: const EdgeInsets.only(bottom: YfSpace.m),
                child: Text(label, style: YfType.strong.copyWith(color: p.ink)),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _SteeringWheelPainter extends CustomPainter {
  _SteeringWheelPainter({
    required this.angleRad,
    required this.rim,
    required this.accent,
    required this.hub,
  });

  final double angleRad;
  final Color rim;
  final Color accent;
  final Color hub;

  @override
  void paint(Canvas canvas, Size size) {
    final c = Offset(size.width / 2, size.height / 2);
    final r = size.width * 0.42;
    canvas.save();
    canvas.translate(c.dx, c.dy);
    canvas.rotate(angleRad);

    // Outer rim
    canvas.drawCircle(
      Offset.zero,
      r,
      Paint()
        ..color = rim
        ..style = PaintingStyle.stroke
        ..strokeWidth = 18,
    );
    // Top center alignment stripe
    canvas.drawArc(
      Rect.fromCircle(center: Offset.zero, radius: r),
      -math.pi / 2 - 0.14,
      0.28,
      false,
      Paint()
        ..color = accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 18,
    );
    // Spokes & center hub
    final spoke = Paint()
      ..color = hub
      ..strokeWidth = 16
      ..strokeCap = StrokeCap.round;
    canvas.drawLine(Offset(-r * 0.85, 0), Offset(r * 0.85, 0), spoke);
    canvas.drawLine(Offset.zero, Offset(0, r * 0.82), spoke);
    canvas.drawCircle(Offset.zero, r * 0.24, Paint()..color = hub);
    canvas.drawCircle(Offset.zero, r * 0.16, Paint()..color = accent);
    canvas.restore();
  }

  @override
  bool shouldRepaint(covariant _SteeringWheelPainter old) => old.angleRad != angleRad;
}

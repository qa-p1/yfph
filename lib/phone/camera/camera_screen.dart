import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Webcam role control screen (`Camera.png`, always dark).
class CameraScreen extends ConsumerStatefulWidget {
  const CameraScreen({
    super.key,
    this.supportsManualFocus = true,
    this.dimTimeout = const Duration(seconds: 60),
    this.viewfinderBuilder,
  });

  final bool supportsManualFocus;
  final Duration dimTimeout;
  final WidgetBuilder? viewfinderBuilder;

  @override
  ConsumerState<CameraScreen> createState() => _CameraScreenState();
}

class _CameraScreenState extends ConsumerState<CameraScreen> {
  Timer? _dimTimer;
  bool _dimmed = false;
  bool _focusLocked = false;
  double _focus = 62;
  Offset? _tapFocusPoint;
  double _baseZoom = 1.0;

  @override
  void initState() {
    super.initState();
    _resetDimTimer();
  }

  @override
  void dispose() {
    _dimTimer?.cancel();
    super.dispose();
  }

  void _resetDimTimer() {
    _dimTimer?.cancel();
    if (_dimmed && mounted) setState(() => _dimmed = false);
    _dimTimer = Timer(widget.dimTimeout, () {
      if (mounted) setState(() => _dimmed = true);
    });
  }

  void _change(CoreApi core, CoreState state, Map<String, Object?> patch) {
    _resetDimTimer();
    final current = state.roles[state.me.id]?[RoleId.camera];
    if (current == null || current.run == RoleRun.off) {
      core.run(StartRole(state.me.id, RoleId.camera, patch));
    } else {
      core.run(ChangeRole(state.me.id, RoleId.camera, patch));
    }
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final status = state.roles[state.me.id]?[RoleId.camera];
    final settings = status?.settings ?? const <String, Object?>{};

    final zoom = ((settings['zoom'] as num?)?.toDouble() ?? 1.0).clamp(0.5, 5.0);
    final res = (settings['res'] as num?)?.toInt() ?? 1080;
    final fps = (settings['fps'] as num?)?.toInt() ?? 30;
    final torch = settings['torch'] as bool? ?? false;
    final lens = settings['lens'] as String? ?? 'front';
    final follow = settings['follow'] as bool? ?? false;
    final brightness = (((settings['brightness'] as num?)?.toDouble() ?? 0.08) + 1) * 50;
    final warmthK = 4800 + (((settings['warmth'] as num?)?.toDouble() ?? -0.08) * 1800);
    final ping = state.me.pingMs ?? 28;

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return Listener(
            onPointerDown: (_) => _resetDimTimer(),
            child: Stack(
              children: [
                Scaffold(
                  body: SafeArea(
                    child: SingleChildScrollView(
                      padding: const EdgeInsets.only(bottom: YfSpace.xl),
                      child: Center(
                        child: ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: YfSize.pageMax),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            spacing: YfSpace.blocks,
                            children: [
                              // Full-bleed viewfinder section
                              GestureDetector(
                                onTapUp: (d) {
                                  _resetDimTimer();
                                  setState(() {
                                    _tapFocusPoint = d.localPosition;
                                    _focusLocked = false;
                                  });
                                },
                                onLongPress: () {
                                  _resetDimTimer();
                                  setState(() => _focusLocked = !_focusLocked);
                                },
                                onScaleStart: (_) => _baseZoom = zoom,
                                onScaleUpdate: (d) {
                                  if (d.scale != 1.0) {
                                    final next = (_baseZoom * d.scale).clamp(0.5, 5.0);
                                    _change(core, state, {
                                      'zoom': double.parse(next.toStringAsFixed(1)),
                                    });
                                  }
                                },
                                child: AspectRatio(
                                  aspectRatio: 0.78,
                                  child: Stack(
                                    fit: StackFit.expand,
                                    children: [
                                      widget.viewfinderBuilder?.call(context) ??
                                          _StylizedCameraPreview(p: p, follow: follow),
                                      if (_tapFocusPoint != null)
                                        Positioned(
                                          left: _tapFocusPoint!.dx - 22,
                                          top: _tapFocusPoint!.dy - 22,
                                          child: Container(
                                            width: 44,
                                            height: 44,
                                            decoration: BoxDecoration(
                                              border: Border.all(color: p.accent, width: 2),
                                              borderRadius: BorderRadius.circular(YfRadii.pill),
                                            ),
                                          ),
                                        ),
                                      // Top bar over picture
                                      Positioned(
                                        top: YfSpace.m,
                                        left: YfSpace.m,
                                        right: YfSpace.m,
                                        child: Row(
                                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                                          children: [
                                            YfIconButton(
                                              icon: Ph.arrowLeft,
                                              label: 'Back',
                                              color: p.bg.withValues(alpha: 0.7),
                                              iconColor: p.ink,
                                              onTap: () => Navigator.of(context).maybePop(),
                                            ),
                                            if (status?.usedBy != null)
                                              YfLive('On in ${status!.usedBy}')
                                            else if (status?.run == RoleRun.on)
                                              const YfLive('Live'),
                                          ],
                                        ),
                                      ),
                                      // Right control rail over picture
                                      Positioned(
                                        right: YfSpace.m,
                                        top: 76,
                                        child: Column(
                                          spacing: YfSpace.s,
                                          children: [
                                            YfIconButton(
                                              icon: Ph.cameraRotate,
                                              label: 'Flip lens',
                                              color: p.surface.withValues(alpha: 0.85),
                                              iconColor: p.ink,
                                              onTap: () => _change(core, state, {
                                                'lens': lens == 'front' ? 'back' : 'front',
                                              }),
                                            ),
                                            YfIconButton(
                                              icon: Ph.flashlight,
                                              label: 'Torch',
                                              filled: torch,
                                              color: torch
                                                  ? p.accent
                                                  : p.surface.withValues(alpha: 0.85),
                                              iconColor: torch ? p.onAccent : p.ink,
                                              onTap: () => _change(core, state, {'torch': !torch}),
                                            ),
                                            YfIconButton(
                                              icon: Ph.magicWand,
                                              label: 'Camera look',
                                              color: p.surface.withValues(alpha: 0.85),
                                              iconColor: p.ink,
                                              onTap: () => context.push('/camera/look'),
                                            ),
                                            YfIconButton(
                                              icon: Ph.textAlignLeft,
                                              label: 'Teleprompter',
                                              color: p.surface.withValues(alpha: 0.85),
                                              iconColor: p.ink,
                                              onTap: () => context.push('/prompter'),
                                            ),
                                            YfIconButton(
                                              icon: Ph.squaresFour,
                                              label: 'Multi-camera',
                                              color: p.surface.withValues(alpha: 0.85),
                                              iconColor: p.ink,
                                              onTap: () => context.push('/multicam'),
                                            ),
                                          ],
                                        ),
                                      ),
                                      // Bottom status pills over picture
                                      Positioned(
                                        left: YfSpace.m,
                                        right: YfSpace.m,
                                        bottom: YfSpace.m,
                                        child: Wrap(
                                          spacing: YfSpace.s,
                                          runSpacing: YfSpace.xs,
                                          children: [
                                            YfPill('${res}p', onPicture: true),
                                            YfPill('$fps fps', onPicture: true),
                                            YfPill('$ping ms', onPicture: true),
                                            if (follow)
                                              const YfPill(
                                                'Following you',
                                                icon: Ph.cornersOut,
                                                onPicture: true,
                                              ),
                                            if (_focusLocked)
                                              const YfPill('Locked', onPicture: true),
                                          ],
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                              Padding(
                                padding: const EdgeInsets.symmetric(horizontal: YfSpace.xl),
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.stretch,
                                  spacing: YfSpace.blocks,
                                  children: [
                                    if (status?.problem != null)
                                      FailureCard(
                                        failure: status!.problem!,
                                        onFix: () => core.run(const RunSetup('camera')),
                                      ),
                                    // Zoom step chips
                                    YfChips<double>(
                                      choices: const [
                                        YfChoice(0.5, '.5'),
                                        YfChoice(1.0, '1'),
                                        YfChoice(2.0, '2'),
                                        YfChoice(5.0, '5'),
                                      ],
                                      value: _nearestZoom(zoom),
                                      onChanged: (z) => _change(core, state, {'zoom': z}),
                                    ),
                                    // Sliders card
                                    YfCard.rows([
                                      if (widget.supportsManualFocus)
                                        YfSliderRow(
                                          label: 'Focus',
                                          icon: Ph.aperture,
                                          value: _focus,
                                          onChanged: (v) {
                                            setState(() {
                                              _focus = v;
                                              _focusLocked = true;
                                            });
                                            _change(core, state, {'focus': v / 100});
                                          },
                                        )
                                      else
                                        Row(
                                          spacing: YfSpace.m,
                                          children: [
                                            Text(
                                              'Focus',
                                              style: YfType.strong.copyWith(color: p.ink),
                                            ),
                                            Expanded(
                                              child: YfChips<bool>(
                                                inCard: true,
                                                choices: const [
                                                  YfChoice(false, 'Auto'),
                                                  YfChoice(true, 'Locked'),
                                                ],
                                                value: _focusLocked,
                                                onChanged: (v) => setState(() => _focusLocked = v),
                                              ),
                                            ),
                                          ],
                                        ),
                                      YfSliderRow(
                                        label: 'Brightness',
                                        icon: Ph.sun,
                                        value: brightness.clamp(0, 100),
                                        onChanged: (v) =>
                                            _change(core, state, {'brightness': (v / 50) - 1}),
                                      ),
                                      YfSliderRow(
                                        label: 'Warmth',
                                        icon: Ph.thermometer,
                                        min: 3000,
                                        max: 6600,
                                        unit: 'K',
                                        value: warmthK.clamp(3000, 6600),
                                        onChanged: (v) =>
                                            _change(core, state, {'warmth': (v - 4800) / 1800}),
                                      ),
                                    ]),
                                    // Quality selector
                                    Row(
                                      spacing: YfSpace.m,
                                      children: [
                                        Text(
                                          'Quality',
                                          style: YfType.strong.copyWith(color: p.ink),
                                        ),
                                        Expanded(
                                          child: YfSegmented<int>(
                                            values: const [720, 1080, 2160],
                                            labels: const ['720p', '1080p', '4K'],
                                            value: res == 720 || res == 2160 ? res : 1080,
                                            onChanged: (r) => _change(core, state, {'res': r}),
                                          ),
                                        ),
                                      ],
                                    ),
                                    Row(
                                      spacing: YfSpace.s,
                                      children: [
                                        Icon(Ph.batteryCharging, size: 16, color: p.accentText),
                                        Expanded(
                                          child: Text(
                                            'Screen dims after a minute to stay cool',
                                            style: YfType.caption.copyWith(color: p.inkSoft),
                                          ),
                                        ),
                                      ],
                                    ),
                                  ],
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
                // 60-second dim screen saver overlay
                if (_dimmed)
                  Positioned.fill(
                    child: GestureDetector(
                      onTap: _resetDimTimer,
                      child: Container(
                        color: p.bg.withValues(alpha: 0.94),
                        alignment: Alignment.center,
                        child: Text(
                          'Camera is live. Tap anywhere to wake screen.',
                          style: YfType.strong.copyWith(color: p.inkSoft),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          );
        },
      ),
    );
  }

  double _nearestZoom(double z) {
    const steps = [0.5, 1.0, 2.0, 5.0];
    var best = steps.first;
    for (final s in steps) {
      if ((z - s).abs() < (z - best).abs()) best = s;
    }
    return best;
  }
}

class _StylizedCameraPreview extends StatelessWidget {
  const _StylizedCameraPreview({required this.p, required this.follow});

  final YfPalette p;
  final bool follow;

  @override
  Widget build(BuildContext context) {
    return Container(
      color: p.raised,
      child: CustomPaint(
        painter: _PortraitPreviewPainter(p: p, showFrame: follow),
      ),
    );
  }
}

class _PortraitPreviewPainter extends CustomPainter {
  const _PortraitPreviewPainter({required this.p, required this.showFrame});

  final YfPalette p;
  final bool showFrame;

  @override
  void paint(Canvas canvas, Size size) {
    // Wall & desk split
    canvas.drawRect(Offset.zero & size, Paint()..color = p.raised);
    canvas.drawRect(
      Rect.fromLTWH(0, size.height * 0.72, size.width, size.height * 0.28),
      Paint()..color = p.surface,
    );

    // Framed picture on wall
    canvas.drawRRect(
      RRect.fromRectAndRadius(
        Rect.fromLTWH(size.width * 0.08, size.height * 0.1, size.width * 0.3, size.height * 0.26),
        const Radius.circular(10),
      ),
      Paint()..color = p.accentSoft,
    );

    // Person torso & head
    final cx = size.width * 0.5;
    final cy = size.height * 0.45;
    final shoulder = Path()
      ..moveTo(cx - size.width * 0.34, size.height)
      ..quadraticBezierTo(cx - size.width * 0.32, size.height * 0.68, cx, size.height * 0.66)
      ..quadraticBezierTo(
        cx + size.width * 0.32,
        size.height * 0.68,
        cx + size.width * 0.34,
        size.height,
      )
      ..close();
    canvas.drawPath(shoulder, Paint()..color = p.ink);
    canvas.drawOval(
      Rect.fromCenter(center: Offset(cx, cy), width: size.width * 0.36, height: size.height * 0.34),
      Paint()..color = YfSwatch.apricot.color,
    );

    // Face framing brackets
    if (showFrame) {
      final box = Rect.fromCenter(
        center: Offset(cx, cy),
        width: size.width * 0.4,
        height: size.height * 0.36,
      );
      final paint = Paint()
        ..color = p.accent
        ..style = PaintingStyle.stroke
        ..strokeWidth = 4
        ..strokeCap = StrokeCap.round;
      const l = 20.0;
      canvas.drawPath(
        Path()
          ..moveTo(box.left, box.top + l)
          ..lineTo(box.left, box.top)
          ..lineTo(box.left + l, box.top)
          ..moveTo(box.right - l, box.top)
          ..lineTo(box.right, box.top)
          ..lineTo(box.right, box.top + l)
          ..moveTo(box.left, box.bottom - l)
          ..lineTo(box.left, box.bottom)
          ..lineTo(box.left + l, box.bottom)
          ..moveTo(box.right - l, box.bottom)
          ..lineTo(box.right, box.bottom)
          ..lineTo(box.right, box.bottom - l),
        paint,
      );
    }
  }

  @override
  bool shouldRepaint(_PortraitPreviewPainter old) => old.p != p || old.showFrame != showFrame;
}

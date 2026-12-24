import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:screen_brightness/screen_brightness.dart';
import 'package:wakelock_plus/wakelock_plus.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/camera_sender.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/phone/camera/camera_picture.dart';
import 'package:yfph/ui/parts.dart';

/// The phone as a webcam (`Camera.png`, always dark).
class CameraScreen extends ConsumerStatefulWidget {
  const CameraScreen({super.key, this.dimTimeout = const Duration(seconds: 60)});

  final Duration dimTimeout;

  @override
  ConsumerState<CameraScreen> createState() => _CameraScreenState();
}

class _CameraScreenState extends ConsumerState<CameraScreen> {
  Timer? _dimTimer;
  bool _dimmed = false;
  Offset? _spot;
  Timer? _spotTimer;
  double _zoomFrom = 1;
  double? _pinch;

  late final CameraSender? _camera = ref.read(phoneMediaProvider)?.camera;

  bool get _live => const {RoleRun.on, RoleRun.starting}.contains(ref.read(_mine).run);

  static final _mine = Provider((ref) {
    final s = ref.watch(stateProvider).value ?? ref.watch(coreProvider).now;
    return s.roles[s.me.id]?[RoleId.camera] ?? const RoleStatus(run: RoleRun.off);
  });

  @override
  void initState() {
    super.initState();
    _wake();
    WakelockPlus.enable().ignore();
  }

  @override
  void dispose() {
    _dimTimer?.cancel();
    _spotTimer?.cancel();
    if (_dimmed) _brightness(null);
    WakelockPlus.disable().ignore();
    super.dispose();
  }

  void _brightness(double? v) {
    if (_camera == null) return;
    (v == null
            ? ScreenBrightness.instance.resetApplicationScreenBrightness()
            : ScreenBrightness.instance.setApplicationScreenBrightness(v))
        .ignore();
  }

  void _wake() {
    _dimTimer?.cancel();
    if (_dimmed && mounted) {
      setState(() => _dimmed = false);
      _brightness(null);
    }
    _dimTimer = Timer(widget.dimTimeout, () {
      if (!mounted || !_live || !ref.keptNow('dim_in_use', true)) return;
      setState(() => _dimmed = true);
      _brightness(0.01);
    });
  }

  void _set(Map<String, Object?> patch) {
    _wake();
    ref.setRole(RoleId.camera, patch);
  }

  void _focusAt(Offset at, Size box, bool front) {
    setState(() => _spot = at);
    _spotTimer?.cancel();
    _spotTimer = Timer(const Duration(seconds: 2), () {
      if (mounted) setState(() => _spot = null);
    });
    _set(const {'lock': false, 'focus': null});
    final size = _camera?.size;
    if (size == null) return;
    // The picture arrives turned with the phone.
    final upright = box.height > box.width ? Size(size.shortestSide, size.longestSide) : size;
    final p = pointInPicture(at, box, upright, mirrored: front);
    unawaited(_camera!.focusAt(p.dx, p.dy));
  }

  void _zoom(double z, CameraAbilities can, Map<String, Object?> s) {
    final wide = can.wide;
    if (z < 1 && can.minZoom > 0.6 && wide != null) {
      _set({'lens': wide.id, 'zoom': 1.0});
    } else if (wide != null && s['lens'] == wide.id) {
      _set({'lens': 'back', 'zoom': z});
    } else {
      _set({'zoom': z});
    }
  }

  @override
  Widget build(BuildContext context) {
    final state = ref.live;
    final status = ref.watch(_mine);
    final s = ref.roleSettings(RoleId.camera);
    final on = _camera == null || _live;
    double number(String k, double or) => (s[k] as num?)?.toDouble() ?? or;

    return ValueListenableBuilder(
      valueListenable:
          _camera?.abilities ??
          ValueNotifier(const CameraAbilities(torch: true, minZoom: 0.5, focus: true)),
      builder: (context, can, _) {
        final lens = s['lens'] as String? ?? 'front';
        final known = can.lenses.where((l) => l.id == lens).firstOrNull;
        final front = known?.front ?? lens != 'back';
        final wideOn = can.wide != null && lens == can.wide!.id;
        final zoom = _pinch ?? (wideOn ? 0.5 : number('zoom', 1));
        final res = number('res', 1080).toInt();
        final fps = number('fps', 30).toInt();
        final locked = s['lock'] == true;
        final ping = state.devices.where((d) => d.active).firstOrNull?.pingMs;
        final notice = ref.watch(careNoticeProvider);

        return Theme(
          data: yfTheme(YfBrand.yfph.dark),
          child: Builder(
            builder: (context) {
              final p = context.yf;
              final picture = LayoutBuilder(
                builder: (context, box) => GestureDetector(
                  onTapUp: on ? (d) => _focusAt(d.localPosition, box.biggest, front) : null,
                  onLongPress: on ? () => _set({'lock': !locked}) : null,
                  onScaleStart: (_) => _zoomFrom = zoom,
                  onScaleUpdate: (d) {
                    if (d.pointerCount < 2) return;
                    final z = (_zoomFrom * d.scale).clamp(can.minZoom, can.maxZoom);
                    setState(() => _pinch = z);
                    ref.setRole(RoleId.camera, {'zoom': double.parse(z.toStringAsFixed(2))});
                  },
                  onScaleEnd: (_) => setState(() => _pinch = null),
                  child: Stack(
                    fit: StackFit.expand,
                    children: [
                      CameraPicture(
                        front: front,
                        off: _camera == null
                            ? SamplePicture(framed: s['follow'] == true)
                            : _Off(starting: status.run == RoleRun.starting),
                      ),
                      if (_spot case final at?)
                        Positioned(
                          left: at.dx - 24,
                          top: at.dy - 24,
                          child: Container(
                            width: 48,
                            height: 48,
                            decoration: BoxDecoration(
                              border: Border.all(color: p.accent, width: 2),
                              borderRadius: BorderRadius.circular(YfRadii.pill),
                            ),
                          ),
                        ),
                      Positioned(
                        top: YfSpace.m,
                        left: YfSpace.m,
                        right: YfSpace.m,
                        child: Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            PictureButton(
                              icon: Ph.arrowLeft,
                              label: 'Back',
                              onTap: () => context.canPop() ? context.pop() : context.go('/home'),
                            ),
                            const Spacer(),
                            if (status.usedBy != null)
                              Flexible(
                                flex: 6,
                                child: FittedBox(child: YfLive('On in ${status.usedBy}')),
                              )
                            else if (status.run == RoleRun.on)
                              const YfLive('Live')
                            else if (status.run == RoleRun.paused)
                              const YfPill('Reconnecting', onPicture: true),
                          ],
                        ),
                      ),
                      Positioned(
                        right: YfSpace.m,
                        top: 72,
                        bottom: YfSpace.m,
                        child: Align(
                          alignment: Alignment.topCenter,
                          child: FittedBox(
                            fit: BoxFit.scaleDown,
                            alignment: Alignment.topCenter,
                            child: Column(
                              spacing: YfSpace.m,
                              children: [
                                PictureButton(
                                  icon: Ph.cameraRotate,
                                  label: 'Other camera',
                                  onTap: () => _set({
                                    'lens': front ? 'back' : 'front',
                                    'zoom': 1.0,
                                    'torch': false,
                                  }),
                                ),
                                if (can.torch)
                                  PictureButton(
                                    icon: Ph.flashlight,
                                    label: 'Torch',
                                    on: s['torch'] == true,
                                    onTap: () => _set({'torch': s['torch'] != true}),
                                  ),
                                PictureButton(
                                  icon: Ph.magicWand,
                                  label: 'Look',
                                  onTap: () => context.push('/camera/look'),
                                ),
                                PictureButton(
                                  icon: Ph.textAlignLeft,
                                  label: 'Teleprompter',
                                  onTap: () => context.push('/prompter'),
                                ),
                                PictureButton(
                                  icon: Ph.squaresFour,
                                  label: 'Several cameras',
                                  onTap: () => context.push('/multicam'),
                                ),
                                if (_live)
                                  PictureButton(
                                    icon: Ph.power,
                                    label: 'Turn the camera off',
                                    onTap: () => ref.stopRole(RoleId.camera),
                                  ),
                              ],
                            ),
                          ),
                        ),
                      ),
                      Positioned(
                        left: YfSpace.m,
                        right: 72,
                        bottom: YfSpace.m,
                        child: Wrap(
                          spacing: YfSpace.s,
                          runSpacing: YfSpace.xs,
                          children: [
                            YfPill(res >= 2160 ? '4K' : '${res}p', onPicture: true),
                            YfPill('$fps fps', onPicture: true),
                            if (ping != null) YfPill('$ping ms', onPicture: true),
                            if (s['follow'] == true)
                              const YfPill('Following you', icon: Ph.userFocus, onPicture: true),
                            if (locked)
                              const YfPill('Locked', icon: Ph.lockSimple, onPicture: true),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              );
              final controls = Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.blocks,
                children: [
                  if (status.problem case final problem?)
                    SetupCard(failure: problem, setup: 'camera'),
                  if (!_live && _camera != null)
                    YfPrimaryButton(
                      icon: Ph.videoCamera,
                      label: 'Start the camera',
                      onTap: () => ref.startRole(context, RoleId.camera),
                    ),
                  if (can.steps.length > 1)
                    YfChips<double>(
                      choices: [
                        for (final z in can.steps) YfChoice(z, z < 1 ? '.5' : z.toStringAsFixed(0)),
                      ],
                      value: can.steps.reduce(
                        (a, b) => (a - zoom).abs() <= (b - zoom).abs() ? a : b,
                      ),
                      onChanged: (z) => _zoom(z, can, s),
                    ),
                  YfCard.rows([
                    if (can.focus)
                      LiveSlider(
                        label: 'Focus',
                        icon: Ph.aperture,
                        labelWidth: 108,
                        value: number('focus', 0.62) * 100,
                        onMoving: (v) => _set({'focus': v / 100}),
                        onChanged: (v) => _set({'focus': v / 100}),
                      )
                    else
                      Row(
                        spacing: YfSpace.m,
                        children: [
                          Icon(Ph.aperture, size: 22, color: p.inkSoft),
                          Text('Focus', style: YfType.strong.copyWith(color: p.ink)),
                          Expanded(
                            child: YfChips<bool>(
                              inCard: true,
                              choices: const [YfChoice(false, 'Auto'), YfChoice(true, 'Locked')],
                              value: locked,
                              onChanged: (v) => _set({'lock': v}),
                            ),
                          ),
                        ],
                      ),
                    LiveSlider(
                      label: 'Brightness',
                      icon: Ph.sun,
                      labelWidth: 108,
                      value: (number('brightness', 0) + 1) * 50,
                      onMoving: (v) => _set({'brightness': v / 50 - 1}),
                      onChanged: (v) => _set({'brightness': v / 50 - 1}),
                    ),
                    LiveSlider(
                      label: 'Warmth',
                      icon: Ph.thermometer,
                      labelWidth: 108,
                      min: 3000,
                      max: 6600,
                      unit: 'K',
                      value: (4800 + number('warmth', 0) * 1800).clamp(3000, 6600),
                      onMoving: (v) => _set({'warmth': (v - 4800) / 1800}),
                      onChanged: (v) => _set({'warmth': (v - 4800) / 1800}),
                    ),
                    Row(
                      spacing: YfSpace.s,
                      children: [
                        Expanded(
                          child: YfQuietButton(
                            icon: Ph.flipHorizontal,
                            label: s['mirror'] == true ? 'Mirrored' : 'Mirror',
                            onTap: () => _set({'mirror': s['mirror'] != true}),
                          ),
                        ),
                        Expanded(
                          child: YfQuietButton(
                            icon: Ph.arrowClockwise,
                            label: 'Rotate',
                            onTap: () => _set({'rotate': (number('rotate', 0) + 90) % 360}),
                          ),
                        ),
                      ],
                    ),
                  ]),
                  _Choice(
                    label: 'Quality',
                    child: YfSegmented<int>(
                      values: [720, if (can.height >= 1080) 1080, if (can.height >= 2160) 2160],
                      labels: [
                        '720p',
                        if (can.height >= 1080) '1080p',
                        if (can.height >= 2160) '4K',
                      ],
                      value: res >= 2160 && can.height >= 2160
                          ? 2160
                          : res >= 1080 && can.height >= 1080
                          ? 1080
                          : 720,
                      onChanged: (r) => _set({'res': r}),
                    ),
                  ),
                  if (can.fps >= 60)
                    _Choice(
                      label: 'Motion',
                      child: YfSegmented<int>(
                        values: const [30, 60],
                        labels: const ['30 fps', '60 fps'],
                        value: fps >= 60 ? 60 : 30,
                        onChanged: (f) => _set({'fps': f}),
                      ),
                    ),
                  Row(
                    spacing: YfSpace.s,
                    children: [
                      Icon(Ph.batteryCharging, size: 18, color: p.accentText),
                      Expanded(
                        child: Text(
                          notice ?? 'Screen dims after a minute to stay cool',
                          style: YfType.caption.copyWith(color: p.inkSoft),
                        ),
                      ),
                    ],
                  ),
                ],
              );
              return Listener(
                onPointerDown: (_) => _wake(),
                child: Stack(
                  children: [
                    Scaffold(
                      body: LayoutBuilder(
                        builder: (context, box) {
                          if (box.maxWidth > box.maxHeight && box.maxWidth >= 600) {
                            // Sideways: the picture on the left, what can be set on the right.
                            return SafeArea(
                              child: Row(
                                children: [
                                  Expanded(
                                    flex: 3,
                                    child: ClipRRect(
                                      borderRadius: BorderRadius.circular(YfRadii.picture),
                                      child: picture,
                                    ),
                                  ),
                                  Expanded(
                                    flex: 2,
                                    child: SingleChildScrollView(
                                      padding: const EdgeInsets.all(YfSpace.l),
                                      child: controls,
                                    ),
                                  ),
                                ],
                              ),
                            );
                          }
                          return SafeArea(
                            child: SingleChildScrollView(
                              padding: const EdgeInsets.only(bottom: YfSpace.xl),
                              child: Center(
                                child: ConstrainedBox(
                                  constraints: const BoxConstraints(maxWidth: YfSize.pageMax),
                                  child: Column(
                                    crossAxisAlignment: CrossAxisAlignment.stretch,
                                    spacing: YfSpace.blocks,
                                    children: [
                                      SizedBox(
                                        height: (box.maxHeight * 0.62).clamp(
                                          360,
                                          box.maxWidth.clamp(0, YfSize.pageMax) * 1.43,
                                        ),
                                        child: picture,
                                      ),
                                      Padding(
                                        padding: const EdgeInsets.symmetric(horizontal: YfSpace.xl),
                                        child: controls,
                                      ),
                                    ],
                                  ),
                                ),
                              ),
                            ),
                          );
                        },
                      ),
                    ),
                    if (_dimmed)
                      Positioned.fill(
                        child: GestureDetector(
                          behavior: HitTestBehavior.opaque,
                          onTap: _wake,
                          child: ColoredBox(
                            color: p.bg.withValues(alpha: 0.97),
                            child: Center(
                              child: Padding(
                                padding: const EdgeInsets.all(YfSpace.xl),
                                child: Text(
                                  'Your camera is on. Tap to wake the screen.',
                                  textAlign: TextAlign.center,
                                  style: YfType.strong.copyWith(color: p.inkSoft),
                                ),
                              ),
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
      },
    );
  }
}

class _Choice extends StatelessWidget {
  const _Choice({required this.label, required this.child});

  final String label;
  final Widget child;

  @override
  Widget build(BuildContext context) => Row(
    spacing: YfSpace.m,
    children: [
      SizedBox(
        width: 72,
        child: Text(label, style: YfType.strong.copyWith(color: context.yf.ink)),
      ),
      Expanded(child: child),
    ],
  );
}

class _Off extends StatelessWidget {
  const _Off({required this.starting});

  final bool starting;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return ColoredBox(
      color: p.surface,
      child: Center(
        child: starting
            ? const CircularProgressIndicator()
            : Column(
                mainAxisSize: MainAxisSize.min,
                spacing: YfSpace.s,
                children: [
                  Icon(Ph.videoCameraSlash, size: 40, color: p.inkSoft),
                  Text('The camera is off', style: YfType.body.copyWith(color: p.inkSoft)),
                ],
              ),
      ),
    );
  }
}

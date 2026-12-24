import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sensors_plus/sensors_plus.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/pad/input.dart';
import 'package:yfph/core/pad/tilt.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/media/pad_sender.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/phone/gamepad/layouts_store.dart';
import 'package:yfph/ui/landscape.dart';
import 'package:yfph/ui/pad_surface.dart';
import 'package:yfph/ui/parts.dart';

/// The phone as a game controller, with any layout (`Gamepad.png`, `Wheel.png`).
class GamepadScreen extends ConsumerWidget {
  const GamepadScreen({super.key, this.layoutId = 'gamepad'});

  final String layoutId;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final layouts = ref.watch(layoutsProvider);
    final layout = layouts.where((l) => l.id == layoutId).firstOrNull ?? layouts.firstOrNull;
    return SidewaysPage(
      child: layout == null
          ? const SizedBox.shrink()
          : Stack(
              children: [
                PadControls(layoutId: layout.id),
                Align(
                  alignment: Alignment.topCenter,
                  child: _Top(title: layout.name),
                ),
              ],
            ),
    );
  }
}

class _Top extends ConsumerWidget {
  const _Top({required this.title});

  final String title;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final state = ref.live;
    final pc = state.devices.where((d) => d.active && d.kind.isComputer).firstOrNull;
    final role = ref.myRole(RoleId.gamepad);
    final ping = pc?.pingMs;
    final bluetooth = ref.watch(bluetoothProvider).inUse;
    final note = switch (role) {
      _ when bluetooth != null => 'Bluetooth gamepad for ${bluetooth.name}',
      RoleStatus(:final problem?) => problem.message,
      _ when pc == null || pc.link != LinkStatus.connected => 'Not connected to a computer',
      _ when pc.kind == DeviceKind.macos => 'A Mac gets keys and mouse, not a controller',
      _ => null,
    };
    return FractionallySizedBox(
      widthFactor: 0.62,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          FittedBox(
            fit: BoxFit.scaleDown,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              spacing: YfSpace.s,
              children: [
                YfIconButton(
                  icon: Ph.x,
                  label: 'Close',
                  onTap: () => context.canPop() ? context.pop() : context.go('/home'),
                ),
                Text(title, style: YfType.strong.copyWith(color: p.ink)),
                if (ping != null) YfPill('$ping ms', accent: true),
                YfIconButton(
                  icon: Ph.slidersHorizontal,
                  label: 'Game layouts',
                  onTap: () => context.push('/layouts'),
                ),
              ],
            ),
          ),
          if (note != null)
            Text(
              note,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: YfType.small.copyWith(color: role.problem == null ? p.inkSoft : p.warn),
            ),
        ],
      ),
    );
  }
}

/// The controls alone, live: they turn the gamepad role on while they are shown. Also lies on top of
/// a streamed game.
class PadControls extends ConsumerStatefulWidget {
  const PadControls({super.key, required this.layoutId, this.onPicture = false});

  final String layoutId;

  /// Lies on a game: lets it shine through and leaves the top to the page.
  final bool onPicture;

  @override
  ConsumerState<PadControls> createState() => _PadControlsState();
}

class _PadControlsState extends ConsumerState<PadControls> with WidgetsBindingObserver {
  final _input = PadInput();
  final _tilt = Tilt();
  StreamSubscription<Object?>? _gyro;
  StreamSubscription<Object?>? _accel;
  StreamSubscription<Object?>? _rumble;
  late final CoreApi _core = ref.read(coreProvider);
  late final PadSender? _pad = ref.read(phoneMediaProvider)?.pad;
  bool _steerSet = false;
  double _steer = 0;

  bool get _hasWheel =>
      ref
          .read(layoutsProvider)
          .where((l) => l.id == widget.layoutId)
          .firstOrNull
          ?.parts
          .any((p) => p.kind == 'wheel') ??
      false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_start());
    _rumble = _pad?.rumble.listen((r) {
      if (ref.keptNow('pad.vibration', true)) {
        unawaited(
          PhoneSystem.instance.call<void>('vibrate', {
            'small': r.$1,
            'large': r.$2,
            'scale': ref.keptNow('pad.vibration_strength', 100.0),
          }),
        );
      }
    });
    _sensors();
  }

  Future<void> _start() async {
    // A Bluetooth gamepad needs nothing on the other side.
    if (ref.read(bluetoothProvider).inUse != null) return;
    try {
      await _core.run(StartRole(_core.now.me.id, RoleId.gamepad, {'layout': widget.layoutId}));
    } on AppFailure {
      // The line at the top says why.
    }
  }

  /// Listens to the tilt only while something uses it.
  void _sensors() {
    final phone =
        defaultTargetPlatform == TargetPlatform.android ||
        defaultTargetPlatform == TargetPlatform.iOS;
    final wheel = _hasWheel;
    final aim = !wheel && ref.keptNow('pad.tilt', false);
    if (!phone || !(wheel || aim)) {
      unawaited(_gyro?.cancel());
      unawaited(_accel?.cancel());
      _gyro = _accel = null;
      _input.aim(Offset.zero);
      return;
    }
    _accel ??= accelerometerEventStream(samplingPeriod: SensorInterval.gameInterval).listen((e) {
      if (e.x.abs() > 3) _tilt.rightSideUp = e.x > 0;
      if (wheel) _onSteer(AccelReading(e.x, e.y, e.z));
    }, onError: (Object _) {});
    if (aim) {
      _gyro ??= gyroscopeEventStream(samplingPeriod: SensorInterval.gameInterval).listen((e) {
        _tilt.aimSensitivity = 0.1 + ref.keptNow('pad.tilt_speed', 55.0) / 40;
        _input.aim(_tilt.aim(GyroReading(e.x, e.y, e.z)));
        _send();
      }, onError: (Object _) {});
    }
  }

  void _onSteer(AccelReading e) {
    if (!_steerSet) {
      _steerSet = true;
      // Held level is straight ahead, whichever way round.
      _tilt.restAngleDegrees = e.x >= 0 ? 0 : 180;
    }
    _tilt.maxSteerDegrees = 90 - ref.keptNow('pad.tilt_speed', 55.0) * 0.7;
    // A little calm, so that the picture does not shake with the hand.
    final now = _tilt.degrees(e);
    final next = _steer + (now - _steer) * 0.4;
    _last = e;
    _input.steer(_tilt.steer(e));
    _send();
    if ((next - _steer).abs() > 0.2) setState(() => _steer = next);
  }

  AccelReading? _last;

  void _send() => _pad?.update(_input.state);

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) {
      _input.letGo();
      _send();
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    unawaited(_gyro?.cancel());
    unawaited(_accel?.cancel());
    unawaited(_rumble?.cancel());
    _input.letGo();
    _send();
    unawaited(_core.run(StopRole(_core.now.me.id, RoleId.gamepad)).catchError((Object _) {}));
    super.dispose();
  }

  Future<void> _mic(bool on) => tryIt(
    context,
    () => _core.run(
      on
          ? StartRole(_core.now.me.id, RoleId.mic, const {'muted': false})
          : StopRole(_core.now.me.id, RoleId.mic),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final layout = ref.watch(layoutsProvider).where((l) => l.id == widget.layoutId).firstOrNull;
    if (layout == null) return const SizedBox.shrink();
    final tilt = ref.kept('pad.tilt', false);
    final shake = ref.kept('pad.vibration', true);
    final mic = const {RoleRun.on, RoleRun.starting}.contains(ref.myRole(RoleId.mic).run);
    ref.listen(keptProvider.select((s) => s['pad.tilt']), (_, _) => _sensors());
    final deg = _steer.round();
    final controls = Stack(
      children: [
        PadSurface(
          layout: layout,
          input: _input,
          onChanged: _send,
          tick: shake,
          stickScale: 0.7 + ref.kept('pad.stick_size', 60.0) / 200,
          steer: _steer,
          onSteerTap: () {
            final e = _last;
            if (e == null) return;
            setState(() {
              _tilt.calibrateRest(e);
              _steer = 0;
            });
          },
          chips: widget.onPicture
              ? const SizedBox.shrink()
              : _Chips(
                  chips: [
                    (
                      Ph.deviceRotate,
                      tilt ? 'Tilt aim on' : 'Tilt aim',
                      tilt,
                      () => ref.keep('pad.tilt', !tilt),
                    ),
                    (Ph.vibrate, 'Vibration', shake, () => ref.keep('pad.vibration', !shake)),
                    (
                      mic ? Ph.microphone : Ph.microphoneSlash,
                      'Chat mic',
                      mic,
                      () => unawaited(_mic(!mic)),
                    ),
                  ],
                ),
        ),
        if (_hasWheel)
          Align(
            alignment: const Alignment(-0.14, -0.5),
            child: IgnorePointer(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text('Tilt to steer', style: YfType.caption.copyWith(color: context.yf.inkSoft)),
                  Text(
                    deg == 0 ? 'Straight' : '${deg.abs()}° ${deg > 0 ? 'right' : 'left'}',
                    style: YfType.number.copyWith(color: context.yf.ink),
                  ),
                ],
              ),
            ),
          ),
      ],
    );
    return widget.onPicture
        ? Padding(
            padding: const EdgeInsets.only(top: 56),
            child: Opacity(opacity: 0.88, child: controls),
          )
        : controls;
  }
}

class _Chips extends StatelessWidget {
  const _Chips({required this.chips});

  final List<(IconData, String, bool, VoidCallback)> chips;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return LayoutBuilder(
      builder: (context, box) => Row(
        mainAxisAlignment: MainAxisAlignment.center,
        children: [
          for (final (icon, label, on, tap) in chips)
            Flexible(
              child: Semantics(
                button: true,
                toggled: on,
                label: label,
                excludeSemantics: true,
                child: GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: tap,
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(
                      minHeight: YfSize.minTap,
                      minWidth: YfSize.minTap,
                    ),
                    child: Center(
                      widthFactor: 1,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: 3),
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 4),
                          decoration: BoxDecoration(
                            color: on ? p.accentSoft : p.raised,
                            borderRadius: BorderRadius.circular(YfRadii.pill),
                          ),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            spacing: 5,
                            children: [
                              Icon(icon, size: 14, color: on ? p.accentText : p.inkSoft),
                              if (box.maxWidth >= 280 * MediaQuery.textScalerOf(context).scale(1))
                                Text(
                                  label,
                                  style: YfType.small.copyWith(
                                    color: on ? p.accentText : p.inkSoft,
                                  ),
                                ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );
  }
}

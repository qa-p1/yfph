import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:screen_brightness/screen_brightness.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/phone/screens/screen_view.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/screen_touch.dart';
import 'package:yfph/ui/screen_parts.dart';
import 'package:yfph/ui/landscape.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/type_bar.dart';

/// The phone is a monitor (`Extended.png`, always dark). Only a small pill lies on the picture, and
/// it makes itself small.
class ExtendedScreen extends ConsumerStatefulWidget {
  const ExtendedScreen({super.key});

  @override
  ConsumerState<ExtendedScreen> createState() => _ExtendedScreenState();
}

class _ExtendedScreenState extends ConsumerState<ExtendedScreen> {
  late final CoreApi _core;
  Timer? _hide;
  Timer? _resize;
  bool _pill = true;
  bool _typing = false;
  Size? _asked;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    _showPill();
  }

  @override
  void dispose() {
    _hide?.cancel();
    _resize?.cancel();
    // What was changed on the computer is how it starts next time.
    final now = _core.now.roles[_core.now.me.id]?[RoleId.screen]?.settings;
    if (now != null) {
      unawaited(_core.run(SaveSettings({'role.screen': now})).catchError((Object _) {}));
    }
    unawaited(_core.run(StopRole(_core.now.me.id, RoleId.screen)).catchError((Object _) {}));
    super.dispose();
  }

  void _showPill() {
    _hide?.cancel();
    _hide = Timer(const Duration(seconds: 5), () {
      if (mounted) setState(() => _pill = false);
    });
    if (!_pill) setState(() => _pill = true);
  }

  /// Starts once the size is known, and again when the phone was turned.
  void _start(Size page) {
    final v = ref.roleSettings(RoleId.screen);
    final size = extraSize(
      page,
      room: v.num0('room', 150),
      pixelRatio: MediaQuery.devicePixelRatioOf(context),
    );
    if (size == _asked) return;
    final first = _asked == null;
    _asked = size;
    _resize?.cancel();
    _resize = Timer(first ? Duration.zero : const Duration(milliseconds: 500), () {
      if (!mounted) return;
      final patch = {'w': size.width.round(), 'h': size.height.round()};
      if (first) {
        unawaited(ref.startRole(context, RoleId.screen, patch));
      } else {
        ref.setRole(RoleId.screen, patch);
      }
    });
  }

  void _leave() => context.canPop() ? context.pop() : context.go('/screens');

  /// Nobody is at the computer, or it sleeps and answers no more.
  bool _sleeps(Map<String, Object?> v) {
    if (_asked == null || !v.yes('sleep', or: true)) return false;
    final rest = ref.watch(topicProvider('rest'));
    return ref.watch(reachableProvider) == null || (rest?.yes('on') ?? false);
  }

  @override
  Widget build(BuildContext context) {
    final v = ref.roleSettings(RoleId.screen);
    final name = ref.pcName;
    final mode = v.str('mode', 'extend');
    final role = ref.myRole(RoleId.screen);
    // Stopped on the computer.
    ref.listen(stateProvider, (old, now) {
      bool on(AsyncValue<CoreState>? s) =>
          s?.value?.roles[s.value?.me.id]?[RoleId.screen]?.run == RoleRun.on;
      final linked = ref.read(reachableProvider) != null;
      if (on(old) && !on(now) && linked && role.problem == null && _asked != null) _leave();
    });
    final screens = ref.watch(pcScreensProvider).value;
    final says = switch (mode) {
      'mirror' => 'This phone shows $name',
      'app' => 'One app of $name',
      _ => 'This phone is monitor ${(screens?.displays.length ?? 1) + 1} of $name',
    };
    return SidewaysPage(
      turn: !v.yes('turn', or: true),
      child: LayoutBuilder(
        builder: (context, box) {
          WidgetsBinding.instance.addPostFrameCallback((_) {
            if (mounted && !_typing) _start(box.biggest);
          });
          return Stack(
            fit: StackFit.expand,
            children: [
              ScreenView(
                role: RoleId.screen,
                touch: v.yes('touch', or: true),
                pen: PenFeel(pressure: v.yes('pressure', or: true)),
                background: context.yf.bg,
                waiting: mode == 'extend'
                    ? 'Adding a screen to $name'
                    : screens?.asks ?? false
                    ? 'Choose on $name what to show'
                    : 'Waiting for the picture',
                sample: ref.watch(coreProvider) is FakeCore ? const _SampleWindow() : null,
              ),
              if (_sleeps(v)) const _Asleep(),
              if (role.problem == null)
                Align(
                  alignment: Alignment.topCenter,
                  child: _Pill(
                    text: says,
                    open: _pill,
                    onOpen: _showPill,
                    onKeyboard: () => setState(() => _typing = true),
                  ),
                ),
              if (_pill || role.problem != null)
                Align(
                  alignment: Alignment.topRight,
                  child: Padding(
                    padding: const EdgeInsets.all(YfSpace.s),
                    child: PictureButton(icon: Ph.x, label: 'Stop second screen', onTap: _leave),
                  ),
                ),
              if (_typing)
                Positioned(
                  left: 0,
                  right: 0,
                  bottom: MediaQuery.viewInsetsOf(context).bottom,
                  child: TypeBar(
                    kind: ref.pc?.kind,
                    onClose: () => setState(() => _typing = false),
                  ),
                ),
            ],
          );
        },
      ),
    );
  }
}

/// Says what this is. After a while only a small handle is left, which brings it back.
class _Pill extends StatelessWidget {
  const _Pill({
    required this.text,
    required this.open,
    required this.onOpen,
    required this.onKeyboard,
  });

  final String text;
  final bool open;
  final VoidCallback onOpen;
  final VoidCallback onKeyboard;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    if (!open) {
      return Semantics(
        button: true,
        label: 'Show the controls',
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: onOpen,
          child: SizedBox(
            width: 88,
            height: YfSize.minTap,
            child: Align(
              alignment: const Alignment(0, -0.7),
              child: Container(
                width: 44,
                height: 5,
                decoration: BoxDecoration(
                  color: p.inkFaint,
                  borderRadius: BorderRadius.circular(YfSpace.xs),
                ),
              ),
            ),
          ),
        ),
      );
    }
    return Padding(
      padding: const EdgeInsets.symmetric(horizontal: 64, vertical: YfSpace.s),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        spacing: YfSpace.s,
        children: [
          Flexible(
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: YfPill(text, icon: Ph.monitor, onPicture: true),
            ),
          ),
          PictureButton(icon: Ph.keyboard, label: 'Keyboard', onTap: onKeyboard),
        ],
      ),
    );
  }
}

/// A chat window that was moved here, for made-up devices.
/// Black, and as dark as the phone can be.
class _Asleep extends StatefulWidget {
  const _Asleep();

  @override
  State<_Asleep> createState() => _AsleepState();
}

class _AsleepState extends State<_Asleep> {
  @override
  void initState() {
    super.initState();
    ScreenBrightness.instance.setApplicationScreenBrightness(0).ignore();
  }

  @override
  void dispose() {
    ScreenBrightness.instance.resetApplicationScreenBrightness().ignore();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Semantics(
    label: 'Dark, because the computer rests',
    child: ColoredBox(color: context.yf.bg),
  );
}

class _SampleWindow extends StatelessWidget {
  const _SampleWindow();

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    Widget line(Color c, String who, String what) => Row(
      spacing: YfSpace.m,
      children: [
        Container(
          width: 38,
          height: 38,
          decoration: BoxDecoration(color: c, borderRadius: BorderRadius.circular(YfRadii.pill)),
        ),
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(who, style: YfType.strong.copyWith(color: p.ink)),
              Text(
                what,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
            ],
          ),
        ),
      ],
    );
    return ColoredBox(
      color: p.accentSoft,
      child: FractionallySizedBox(
        widthFactor: 0.8,
        heightFactor: 0.7,
        alignment: const Alignment(0, 0.3),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(YfRadii.quiet),
          child: ColoredBox(
            color: p.surface,
            child: MediaQuery.withNoTextScaling(
              child: SingleChildScrollView(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Container(
                      color: p.raised,
                      padding: const EdgeInsets.all(YfSpace.m),
                      child: Text(
                        'Team chat, moved here from Desk PC',
                        style: YfType.strong.copyWith(color: p.ink),
                      ),
                    ),
                    Padding(
                      padding: const EdgeInsets.all(YfSpace.l),
                      child: Column(
                        spacing: YfSpace.l,
                        children: [
                          line(p.accent, 'Mia', 'The camera fix is in. Can you try it?'),
                          line(YfSwatch.sun.color, 'Sam', 'Works here, 28 ms on Wi-Fi.'),
                          line(p.accent, 'Mia', 'Nice. Shipping it.'),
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
    );
  }
}

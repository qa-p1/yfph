import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/phone/screens/screen_view.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/phone/gamepad/gamepad_screen.dart';
import 'package:yfph/phone/gamepad/layouts_store.dart';
import 'package:yfph/phone/screens/screen_parts.dart';
import 'package:yfph/ui/landscape.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/sample_game.dart';
import 'package:yfph/ui/type_bar.dart';

/// The computer's game on the phone, with the gamepad on top and its sound (`Stream.png`).
class StreamScreen extends ConsumerStatefulWidget {
  const StreamScreen({super.key});

  @override
  ConsumerState<StreamScreen> createState() => _StreamScreenState();
}

class _StreamScreenState extends ConsumerState<StreamScreen> {
  late final CoreApi _core;
  Timer? _count;
  int? _fps;
  bool _typing = false;

  /// The sound was already on before this page came.
  bool _hadSound = false;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    WidgetsBinding.instance.addPostFrameCallback((_) => unawaited(_start()));
    _count = Timer.periodic(const Duration(seconds: 1), (_) async {
      final n = await ref.read(phoneMediaProvider)?.screens[RoleId.stream]?.fps();
      if (mounted && n != _fps) setState(() => _fps = n);
    });
  }

  Future<void> _start() async {
    if (!mounted) return;
    _hadSound = _core.now.roles[_core.now.me.id]?[RoleId.pcSound]?.run == RoleRun.on;
    if (!await ref.startRole(context, RoleId.stream) || !mounted) return;
    if (!_hadSound && ref.keptNow('stream.sound', true)) {
      unawaited(ref.startRole(context, RoleId.pcSound));
    }
  }

  @override
  void dispose() {
    _count?.cancel();
    final me = _core.now.me.id;
    unawaited(_core.run(StopRole(me, RoleId.stream)).catchError((Object _) {}));
    if (!_hadSound) {
      unawaited(_core.run(StopRole(me, RoleId.pcSound)).catchError((Object _) {}));
    }
    super.dispose();
  }

  static String _short(String s) => s.characters.length > 28 ? '${s.characters.take(27)}…' : s;

  Future<void> _pick() async {
    final got = await pickSource(context, title: 'What to stream');
    if (got != null) ref.setRole(RoleId.stream, {'source': got});
  }

  @override
  Widget build(BuildContext context) {
    final layouts = ref.watch(layoutsProvider);
    final chosen = ref.kept('stream.layout', 'gamepad');
    final layout = layouts.where((l) => l.id == chosen).firstOrNull ?? layouts.firstOrNull;
    final sound = ref.myRole(RoleId.pcSound).run == RoleRun.on;
    final pc = ref.pc;
    final fake = ref.watch(coreProvider) is FakeCore;
    final fps = _fps ?? (fake ? 60 : null);
    final facts = [if (fps != null) '$fps fps', if (pc?.pingMs != null) '${pc!.pingMs} ms'];
    final win = sourceId(ref.roleSettings(RoleId.stream), 'window');
    final app = ref
        .watch(pcScreensProvider)
        .value
        ?.windows
        .where((w) => w.str('id') == win)
        .firstOrNull;
    final title = app == null
        ? 'Your PC game, running on ${ref.pcName}'
        : '${_short(app.str('title'))}, running on ${ref.pcName}';
    return SidewaysPage(
      child: Stack(
        fit: StackFit.expand,
        children: [
          ScreenView(
            role: RoleId.stream,
            touch: false,
            sample: const SampleGame(),
            background: context.yf.bg,
            waiting: 'Waiting for the game',
          ),
          if (layout != null && !_typing) PadControls(layoutId: layout.id, onPicture: true),
          Align(
            alignment: Alignment.topCenter,
            child: Padding(
              padding: const EdgeInsets.all(YfSpace.s),
              child: Row(
                spacing: YfSpace.s,
                children: [
                  PictureButton(
                    icon: Ph.x,
                    label: 'Close',
                    onTap: () => context.canPop() ? context.pop() : context.go('/home'),
                  ),
                  Expanded(
                    child: Align(
                      alignment: Alignment.centerLeft,
                      heightFactor: 1,
                      child: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Row(
                          spacing: YfSpace.s,
                          children: [
                            Semantics(
                              button: true,
                              label: '$title. Choose another one',
                              excludeSemantics: true,
                              child: GestureDetector(
                                behavior: HitTestBehavior.opaque,
                                onTap: _pick,
                                child: ConstrainedBox(
                                  constraints: const BoxConstraints(minHeight: YfSize.minTap),
                                  child: Center(
                                    widthFactor: 1,
                                    child: YfPill(title, icon: Ph.monitor, onPicture: true),
                                  ),
                                ),
                              ),
                            ),
                            if (facts.isNotEmpty) YfPill(facts.join(', '), onPicture: true),
                          ],
                        ),
                      ),
                    ),
                  ),
                  PictureButton(
                    icon: Ph.gameController,
                    label: 'Another controller',
                    onTap: layouts.length < 2 || layout == null
                        ? null
                        : () => ref.keep(
                            'stream.layout',
                            layouts[(layouts.indexOf(layout) + 1) % layouts.length].id,
                          ),
                  ),
                  PictureButton(
                    icon: Ph.keyboard,
                    label: 'Keyboard',
                    on: _typing,
                    onTap: () => setState(() => _typing = !_typing),
                  ),
                  PictureButton(
                    icon: sound ? Ph.speakerHigh : Ph.speakerSlash,
                    label: sound ? 'Turn the sound off' : 'Turn the sound on',
                    onTap: () {
                      ref.keep('stream.sound', !sound);
                      sound
                          ? ref.stopRole(RoleId.pcSound)
                          : unawaited(ref.startRole(context, RoleId.pcSound));
                    },
                  ),
                ],
              ),
            ),
          ),
          if (_typing)
            Positioned(
              left: 0,
              right: 0,
              bottom: MediaQuery.viewInsetsOf(context).bottom,
              child: TypeBar(kind: pc?.kind, onClose: () => setState(() => _typing = false)),
            ),
        ],
      ),
    );
  }
}

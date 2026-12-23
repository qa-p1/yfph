import 'dart:async';

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart' hide TextInput;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/phone/screens/screen_view.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/gestures.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/screens/screen_parts.dart';
import 'package:yfph/ui/landscape.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/type_bar.dart';

/// The computer's screen in the hand (`Remote.png`, always dark): touch it, or slide below it.
class RemoteScreen extends ConsumerStatefulWidget {
  const RemoteScreen({super.key});

  @override
  ConsumerState<RemoteScreen> createState() => _RemoteScreenState();
}

class _RemoteScreenState extends ConsumerState<RemoteScreen> {
  late final CoreApi _core;
  final _zoom = ScreenZoom();
  final _picture = GlobalKey();
  bool _typing = false;
  bool _full = false;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) unawaited(ref.startRole(context, RoleId.remote));
    });
  }

  @override
  void dispose() {
    unawaited(_core.run(StopRole(_core.now.me.id, RoleId.remote)).catchError((Object _) {}));
    _zoom.dispose();
    super.dispose();
  }

  void _combo(String key) => _core.input(ComboInput([Hid.main(ref.pcNow?.kind), Hid.of(key)!]));

  Future<void> _nextMonitor() async {
    final all = ref.read(pcScreensProvider).value;
    if (all == null || all.asks || all.displays.length < 2) {
      final got = await pickSource(context, title: 'Show');
      if (got != null) ref.setRole(RoleId.remote, {'source': got});
    } else {
      final now = sourceId(ref.roleNow(RoleId.remote), 'display') ?? '';
      final next = all.after(now)!;
      ref.setRole(RoleId.remote, {'source': displaySource(next.str('id'))});
      say(context, next.str('name'));
    }
    _zoom.reset();
  }

  Future<void> _power(String what) async {
    if (what == 'sleep') {
      final sure = await showYfSheet<bool>(
        context,
        builder: (context) => Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Text(
              'Put ${ref.pcName} to sleep?',
              style: YfType.heading.copyWith(color: context.yf.ink),
            ),
            YfPrimaryButton(label: 'Sleep', onTap: () => Navigator.of(context).pop(true)),
            YfQuietButton(label: 'Not now', onTap: () => Navigator.of(context).pop(false)),
          ],
        ),
      );
      if (sure != true || !mounted) return;
    }
    await tryIt(context, () => _core.ask('power.do', {'do': what}));
  }

  Widget _view() => ScreenView(key: _picture, role: RoleId.remote, zoom: _zoom);

  @override
  Widget build(BuildContext context) {
    ref.watch(pcScreensProvider);
    final pc = ref.pc;
    final keys = _typing
        ? TypeBar(kind: pc?.kind, onClose: () => setState(() => _typing = false))
        : null;
    if (_full) {
      return PopScope(
        canPop: false,
        onPopInvokedWithResult: (_, _) => setState(() => _full = false),
        child: SidewaysPage(
          child: Stack(
            fit: StackFit.expand,
            children: [
              _view(),
              Align(
                alignment: Alignment.topRight,
                child: Padding(
                  padding: const EdgeInsets.all(YfSpace.s),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    spacing: YfSpace.s,
                    children: [
                      PictureButton(
                        icon: Ph.cornersIn,
                        label: 'Leave full screen',
                        onTap: () => setState(() => _full = false),
                      ),
                      PictureButton(
                        icon: Ph.keyboard,
                        label: 'Keyboard',
                        onTap: () => setState(() => _typing = !_typing),
                      ),
                    ],
                  ),
                ),
              ),
              if (keys != null)
                Positioned(
                  left: 0,
                  right: 0,
                  bottom: MediaQuery.viewInsetsOf(context).bottom,
                  child: keys,
                ),
            ],
          ),
        ),
      );
    }
    final ping = pc?.pingMs;
    final problem = ref.myRole(RoleId.remote).problem;
    final sources = ref.watch(pcScreensProvider).value;
    final shown = sources?.displays
        .where((d) => d.str('id') == sourceId(ref.roleSettings(RoleId.remote), 'display'))
        .firstOrNull;
    final main = shown ?? sources?.main;
    final shape = main == null || main.num0('height') == 0
        ? 16 / 9
        : (main.num0('width') / main.num0('height')).clamp(1.0, 2.4);
    return DarkPage(
      builder: (context) {
        final p = context.yf;
        final reach = ref.watch(reachableProvider) != null;
        Widget round(IconData icon, String label, VoidCallback onTap) => YfIconButton(
          icon: icon,
          label: label,
          size: 48,
          color: p.surface,
          onTap: reach ? onTap : null,
        );
        return Scaffold(
          body: SafeArea(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: YfSize.pageMax),
                child: Column(
                  children: [
                    Expanded(
                      child: LayoutBuilder(
                        builder: (context, box) => SingleChildScrollView(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            spacing: YfSpace.blocks,
                            children: [
                              Padding(
                                padding: const EdgeInsets.fromLTRB(20, 14, 20, 0),
                                child: YfTopBar(
                                  title: pc?.name ?? 'Control the PC',
                                  actions: [
                                    if (ping != null) YfPill('$ping ms', accent: true),
                                    YfIconButton(
                                      icon: Ph.cornersOut,
                                      label: 'Full screen',
                                      onTap: reach ? () => setState(() => _full = true) : null,
                                    ),
                                  ],
                                ),
                              ),
                              AspectRatio(aspectRatio: shape.toDouble(), child: _view()),
                              Padding(
                                padding: const EdgeInsets.fromLTRB(20, 0, 20, 20),
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.stretch,
                                  spacing: YfSpace.blocks,
                                  children: [
                                    if (problem != null) FailureCard(failure: problem),
                                    if (!reach)
                                      const YfCard(
                                        child: YfRow(
                                          icon: Ph.plugs,
                                          title: 'No computer connected',
                                          detail: 'Its screen shows up here when it is.',
                                          trailing: SizedBox.shrink(),
                                        ),
                                      ),
                                    FittedBox(
                                      fit: BoxFit.scaleDown,
                                      child: SizedBox(
                                        width: box.maxWidth < 360 ? 360 : box.maxWidth - 40,
                                        child: Row(
                                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                                          children: [
                                            round(
                                              Ph.gameController,
                                              'Show gamepad',
                                              () => context.push('/stream'),
                                            ),
                                            round(Ph.copy, 'Copy', () => _combo('c')),
                                            round(Ph.clipboardText, 'Paste', () => _combo('v')),
                                            round(Ph.magnifyingGlassPlus, 'Zoom in', _zoom.step),
                                            round(Ph.monitor, 'Next monitor', _nextMonitor),
                                            round(
                                              Ph.keyboard,
                                              'Keyboard',
                                              () => setState(() => _typing = !_typing),
                                            ),
                                          ],
                                        ),
                                      ),
                                    ),
                                    if (!_typing) ...[
                                      const _Strip(),
                                      const _Playing(),
                                      Row(
                                        spacing: YfSpace.cards,
                                        children: [
                                          for (final (label, tap) in [
                                            ('Sleep', () => unawaited(_power('sleep'))),
                                            ('Lock', () => unawaited(_power('lock'))),
                                            ('Sound', () => unawaited(context.push('/sound'))),
                                            ('Deck', () => unawaited(context.push('/deck'))),
                                          ])
                                            Expanded(
                                              child: YfPress(
                                                color: p.surface,
                                                radius: YfRadii.quiet,
                                                label: label,
                                                onTap: reach || label == 'Deck' ? tap : null,
                                                child: SizedBox(
                                                  height: YfSize.quiet + 4,
                                                  child: Center(
                                                    child: FittedBox(
                                                      fit: BoxFit.scaleDown,
                                                      child: Text(
                                                        label,
                                                        style: YfType.strong.copyWith(color: p.ink),
                                                      ),
                                                    ),
                                                  ),
                                                ),
                                              ),
                                            ),
                                        ],
                                      ),
                                    ],
                                  ],
                                ),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                    ?keys,
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

/// The strip below the picture, which works like a touchpad.
class _Strip extends ConsumerStatefulWidget {
  const _Strip();

  @override
  ConsumerState<_Strip> createState() => _StripState();
}

class _StripState extends ConsumerState<_Strip> {
  late final Gestures _hand;

  @override
  void initState() {
    super.initState();
    final feel = ref.roleNow(RoleId.touchpad);
    _hand = Gestures(
      ref.read(coreProvider).input,
      settings: TouchpadSettings(
        speed: feel.num0('speed', 1),
        natural: feel.yes('natural', or: true),
        target: ref.pcNow?.kind ?? DeviceKind.windows,
        padHeight: 0,
      ),
    );
  }

  @override
  void dispose() {
    _hand.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return RawGestureDetector(
      // The page must not scroll while a finger slides here.
      gestures: {_Own: GestureRecognizerFactoryWithHandlers<_Own>(_Own.new, (_) {})},
      behavior: HitTestBehavior.opaque,
      child: Listener(
        behavior: HitTestBehavior.opaque,
        onPointerDown: (e) => _hand.down(e.pointer, e.localPosition, e.timeStamp),
        onPointerMove: (e) => _hand.move(e.pointer, e.localPosition, e.timeStamp),
        onPointerUp: (e) => _hand.up(e.pointer, e.timeStamp),
        onPointerCancel: (_) => _hand.cancel(),
        child: Semantics(
          label: 'Touchpad. Slide to move the pointer, tap to click.',
          excludeSemantics: true,
          child: Container(
            constraints: const BoxConstraints(minHeight: 248),
            padding: const EdgeInsets.all(YfSpace.xl),
            decoration: BoxDecoration(
              color: p.surface,
              borderRadius: BorderRadius.circular(YfRadii.picture),
            ),
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              spacing: YfSpace.s,
              children: [
                Icon(Ph.cursor, size: 38, color: p.accentText),
                Text(
                  'Slide to move the pointer',
                  textAlign: TextAlign.center,
                  style: YfType.strong.copyWith(color: p.ink),
                ),
                Text(
                  'Or touch the picture directly',
                  textAlign: TextAlign.center,
                  style: YfType.caption.copyWith(color: p.inkSoft),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Takes every finger at once, so that no list below it scrolls.
class _Own extends EagerGestureRecognizer {
  _Own();
}

/// What plays on the computer, and how loud.
class _Playing extends ConsumerWidget {
  const _Playing();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final plays = ref.watch(topicProvider('playing'))?.yes('playing') ?? false;
    final volume = (ref.watch(topicProvider('mixer'))?.num0('volume', 0) ?? 0) * 100;
    void key(MediaKey k) {
      unawaited(HapticFeedback.selectionClick());
      core.input(MediaInput(k));
    }

    return YfCard(
      child: Column(
        children: [
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceEvenly,
            children: [
              YfIconButton(
                icon: PhFill.skipBack,
                label: 'Previous',
                size: 48,
                onTap: () => key(MediaKey.prev),
              ),
              YfIconButton(
                icon: plays ? PhFill.pause : PhFill.play,
                label: plays ? 'Pause' : 'Play',
                filled: true,
                size: 60,
                onTap: () => key(MediaKey.play),
              ),
              YfIconButton(
                icon: PhFill.skipForward,
                label: 'Next',
                size: 48,
                onTap: () => key(MediaKey.next),
              ),
            ],
          ),
          LiveSlider(
            label: 'Volume',
            icon: Ph.speakerHigh,
            value: volume.clamp(0, 100).toDouble(),
            onMoving: (v) => core.hint('mixer.all', {'volume': v / 100}),
            onChanged: (v) => core.hint('mixer.all', {'volume': v / 100}),
          ),
        ],
      ),
    );
  }
}

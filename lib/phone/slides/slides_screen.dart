import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// Shared slide timer state that keeps running even when the user leaves SlidesScreen.
class SlidesTimerState {
  static final SlidesTimerState instance = SlidesTimerState._();
  SlidesTimerState._();

  final Stopwatch _watch = Stopwatch();
  Duration offset = const Duration(minutes: 12, seconds: 34);

  Duration get elapsed => offset + _watch.elapsed;
  bool get running => _watch.isRunning;

  void start() => _watch.start();
  void pause() => _watch.stop();
  void reset() {
    _watch.reset();
    offset = Duration.zero;
  }
}

/// Presenter remote (`Slides.png`, always dark).
class SlidesScreen extends ConsumerStatefulWidget {
  const SlidesScreen({
    super.key,
    this.slideNumber = 7,
    this.slideCount = 24,
    this.slideTitle = 'One phone, ten tools',
    this.nextTitle = 'How pairing works',
    this.notes = 'Hold up the old phone. Ask who has one in a drawer. Pause for hands.',
    this.showDeckInfo = true,
  });

  final int slideNumber;
  final int slideCount;
  final String slideTitle;
  final String nextTitle;
  final String notes;
  final bool showDeckInfo;

  @override
  ConsumerState<SlidesScreen> createState() => _SlidesScreenState();
}

class _SlidesScreenState extends ConsumerState<SlidesScreen> {
  String _pointerMode = 'laser';
  bool _blackScreen = false;
  bool _whiteScreen = false;
  bool _buzzAt5 = true;
  late int _currentSlide;
  Timer? _ticker;

  @override
  void initState() {
    super.initState();
    _currentSlide = widget.slideNumber;
    SlidesTimerState.instance.start();
    _ticker = Timer.periodic(const Duration(seconds: 1), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    _ticker?.cancel();
    super.dispose();
  }

  void _next(CoreApi core) {
    setState(() => _currentSlide = (_currentSlide + 1).clamp(1, widget.slideCount));
    core.input(const KeyInput(0x4F, down: true)); // Right Arrow
    core.input(const KeyInput(0x4F, down: false));
  }

  void _prev(CoreApi core) {
    setState(() => _currentSlide = (_currentSlide - 1).clamp(1, widget.slideCount));
    core.input(const KeyInput(0x50, down: true)); // Left Arrow
    core.input(const KeyInput(0x50, down: false));
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final elapsed = SlidesTimerState.instance.elapsed;
    final mm = elapsed.inMinutes.toString().padLeft(2, '0');
    final ss = (elapsed.inSeconds % 60).toString().padLeft(2, '0');

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return KeyboardListener(
            focusNode: FocusNode(),
            onKeyEvent: (e) {
              if (e is! KeyDownEvent) return;
              if (e.logicalKey == LogicalKeyboardKey.audioVolumeDown) _next(core);
              if (e.logicalKey == LogicalKeyboardKey.audioVolumeUp) _prev(core);
            },
            child: YfPage(
              title: 'Presenting',
              actions: [YfLive('$mm:$ss')],
              children: [
                if (widget.showDeckInfo) ...[
                  YfCard(
                    color: YfSwatch.sun.color,
                    padding: const EdgeInsets.all(YfSpace.xl),
                    child: Row(
                      spacing: YfSpace.l,
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            spacing: YfSpace.m,
                            children: [
                              Text(
                                widget.slideTitle,
                                style: YfType.heading.copyWith(color: YfSwatch.sun.on),
                              ),
                              Container(
                                height: 6,
                                width: 120,
                                decoration: BoxDecoration(
                                  color: YfSwatch.sun.on.withValues(alpha: 0.35),
                                  borderRadius: BorderRadius.circular(3),
                                ),
                              ),
                              Container(
                                height: 6,
                                width: 88,
                                decoration: BoxDecoration(
                                  color: YfSwatch.sun.on.withValues(alpha: 0.35),
                                  borderRadius: BorderRadius.circular(3),
                                ),
                              ),
                            ],
                          ),
                        ),
                        Container(
                          width: 72,
                          height: 72,
                          decoration: BoxDecoration(
                            color: YfSwatch.cobalt.color,
                            borderRadius: BorderRadius.circular(YfRadii.primary),
                          ),
                        ),
                      ],
                    ),
                  ),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.spaceBetween,
                    spacing: YfSpace.s,
                    children: [
                      Text(
                        'Slide $_currentSlide of ${widget.slideCount}',
                        style: YfType.strong.copyWith(color: p.ink),
                      ),
                      Flexible(
                        child: Text(
                          'Next: "${widget.nextTitle}"',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: YfType.caption.copyWith(color: p.inkSoft),
                        ),
                      ),
                    ],
                  ),
                  YfCard(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: YfSpace.s,
                      children: [
                        Text('Your notes', style: YfType.caption.copyWith(color: p.inkSoft)),
                        Text(widget.notes, style: YfType.strong.copyWith(color: p.ink)),
                      ],
                    ),
                  ),
                ],
                // Dominant Next button + Back button matching Slides.png
                Row(
                  spacing: YfSpace.m,
                  children: [
                    YfIconButton(
                      icon: Ph.caretLeft,
                      label: 'Previous slide',
                      size: 76,
                      color: p.surface,
                      iconColor: p.ink,
                      onTap: () => _prev(core),
                    ),
                    Expanded(
                      child: YfPress(
                        onTap: () => _next(core),
                        radius: YfRadii.picture,
                        color: p.accent,
                        haptic: true,
                        label: 'Next slide',
                        child: SizedBox(
                          height: 124,
                          child: Row(
                            mainAxisAlignment: MainAxisAlignment.center,
                            spacing: YfSpace.s,
                            children: [
                              Text('Next', style: YfType.headline.copyWith(color: p.onAccent)),
                              Icon(Ph.caretRight, size: 24, color: p.onAccent),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
                YfSegmented<String>(
                  values: const ['laser', 'spotlight', 'magnify', 'draw'],
                  labels: const ['Laser', 'Spotlight', 'Magnify', 'Draw'],
                  value: _pointerMode,
                  onChanged: (m) {
                    setState(() => _pointerMode = m);
                    core.run(ChangeRole(state.me.id, RoleId.slides, {'pointer': m}));
                  },
                ),
                Text(
                  'Hold the volume key to point.',
                  textAlign: TextAlign.center,
                  style: YfType.caption.copyWith(color: p.inkSoft),
                ),
                Row(
                  spacing: YfSpace.cards,
                  children: [
                    Expanded(
                      child: YfQuietButton(
                        label: 'Black screen',
                        icon: Ph.moon,
                        onPage: true,
                        onTap: () {
                          setState(() => _blackScreen = !_blackScreen);
                          core.input(const KeyInput(0x05, down: true)); // B
                          core.input(const KeyInput(0x05, down: false));
                        },
                      ),
                    ),
                    Expanded(
                      child: YfQuietButton(
                        label: _whiteScreen ? 'Resume slide' : 'White screen',
                        icon: Ph.scribbleLoop,
                        onPage: true,
                        onTap: () {
                          setState(() => _whiteScreen = !_whiteScreen);
                          core.input(const KeyInput(0x1A, down: true)); // W
                          core.input(const KeyInput(0x1A, down: false));
                        },
                      ),
                    ),
                  ],
                ),
                YfCard(
                  child: YfSwitchRow(
                    icon: Ph.vibrate,
                    title: 'Buzz at 5 minutes left',
                    value: _buzzAt5,
                    onChanged: (v) {
                      setState(() => _buzzAt5 = v);
                      core.run(ChangeRole(state.me.id, RoleId.slides, {'buzz_min': v ? 5 : 0}));
                    },
                  ),
                ),
              ],
            ),
          );
        },
      ),
    );
  }
}

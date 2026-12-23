import 'dart:async';

import 'package:flutter/scheduler.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/gestures.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/keyboard/keyboard_screen.dart';
import 'package:yfph/ui/parts.dart';

/// Multi-touch Touchpad / Air mouse / Laser screen (`Touchpad.png`, always dark).
/// In landscape on wide tablets (`>= 720` px), renders touchpad beside keyboard.
class TouchpadScreen extends ConsumerStatefulWidget {
  const TouchpadScreen({super.key});

  @override
  ConsumerState<TouchpadScreen> createState() => _TouchpadScreenState();
}

class _TouchpadScreenState extends ConsumerState<TouchpadScreen> {
  String _mode = 'touchpad';
  Gestures? _gestures;
  double _pendingDx = 0;
  double _pendingDy = 0;
  bool _frameScheduled = false;
  bool _leftDown = false;
  bool _rightDown = false;
  bool _middleDown = false;

  void _enqueueEvent(CoreApi core, InputEvent event) {
    if (event is MoveInput) {
      _pendingDx += event.dx;
      _pendingDy += event.dy;
      if (!_frameScheduled) {
        _frameScheduled = true;
        SchedulerBinding.instance.addPostFrameCallback((_) {
          _frameScheduled = false;
          if (!mounted) return;
          if (_pendingDx != 0 || _pendingDy != 0) {
            core.input(MoveInput(_pendingDx, _pendingDy));
            _pendingDx = 0;
            _pendingDy = 0;
          }
        });
      }
      return;
    }
    core.input(event);
  }

  Gestures _ensureGestures(CoreApi core, CoreState state, double padHeight) {
    final roleSettings =
        state.roles[state.me.id]?[RoleId.touchpad]?.settings ?? const <String, Object?>{};
    final speed = (roleSettings['speed'] as num?)?.toDouble() ?? 1.0;
    final natural = roleSettings['natural'] as bool? ?? true;
    final tap = roleSettings['tap'] as bool? ?? true;
    final activePc = state.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final cfg = TouchpadSettings(
      speed: speed,
      natural: natural,
      tap: tap,
      target: activePc?.kind ?? DeviceKind.windows,
      padHeight: padHeight,
    );
    final existing = _gestures;
    if (existing != null) {
      existing.settings = cfg;
      return existing;
    }
    final created = Gestures((e) => _enqueueEvent(core, e), settings: cfg);
    _gestures = created;
    return created;
  }

  @override
  void dispose() {
    _gestures?.cancel();
    super.dispose();
  }

  Future<void> _openSettings(BuildContext context, CoreApi core, CoreState state) async {
    final roleSettings =
        state.roles[state.me.id]?[RoleId.touchpad]?.settings ?? const <String, Object?>{};
    var speed = ((roleSettings['speed'] as num?)?.toDouble() ?? 1.0).clamp(0.4, 2.5);
    var natural = roleSettings['natural'] as bool? ?? true;
    var tap = roleSettings['tap'] as bool? ?? true;

    await showYfSheet<void>(
      context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setModal) => Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Text('Touchpad settings', style: YfType.heading.copyWith(color: ctx.yf.ink)),
            YfSliderRow(
              label: 'Pointer speed',
              icon: Ph.gauge,
              value: speed * 40,
              min: 16,
              max: 100,
              onChanged: (v) {
                setModal(() => speed = v / 40);
                core.run(ChangeRole(state.me.id, RoleId.touchpad, {'speed': speed}));
              },
            ),
            YfSwitchRow(
              icon: Ph.arrowsDownUp,
              title: 'Natural scrolling',
              value: natural,
              onChanged: (v) {
                setModal(() => natural = v);
                core.run(ChangeRole(state.me.id, RoleId.touchpad, {'natural': v}));
              },
            ),
            YfSwitchRow(
              icon: Ph.handTap,
              title: 'Tap to click',
              value: tap,
              onChanged: (v) {
                setModal(() => tap = v);
                core.run(ChangeRole(state.me.id, RoleId.touchpad, {'tap': v}));
              },
            ),
          ],
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final status = state.roles[state.me.id]?[RoleId.touchpad];
    final width = MediaQuery.sizeOf(context).width;
    final sideBySide = width >= 720;

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final padColumn = Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.blocks,
            children: [
              if (status?.problem != null)
                FailureCard(
                  failure: status!.problem!,
                  onFix: () => core.run(const RunSetup('input')),
                ),
              YfSegmented<String>(
                values: const ['touchpad', 'air', 'laser'],
                labels: const ['Touchpad', 'Air mouse', 'Laser'],
                value: _mode,
                onChanged: (m) {
                  setState(() => _mode = m);
                  core.run(ChangeRole(state.me.id, RoleId.touchpad, {'mode': m}));
                },
              ),
              // Main interactive touchpad surface blocking edge back-swipes inside the pad
              PopScope(
                canPop: true,
                child: LayoutBuilder(
                  builder: (context, constraints) {
                    const padHeight = 400.0;
                    final gestures = _ensureGestures(core, state, padHeight);
                    return Container(
                      key: const ValueKey('touchpad_surface'),
                      height: padHeight,
                      decoration: BoxDecoration(
                        color: p.surface,
                        borderRadius: BorderRadius.circular(YfRadii.picture),
                      ),
                      child: Stack(
                        children: [
                          Positioned.fill(
                            child: Listener(
                              behavior: HitTestBehavior.opaque,
                              onPointerDown: (e) =>
                                  gestures.down(e.pointer, e.localPosition, e.timeStamp),
                              onPointerMove: (e) =>
                                  gestures.move(e.pointer, e.localPosition, e.timeStamp),
                              onPointerUp: (e) => gestures.up(e.pointer, e.timeStamp),
                              onPointerCancel: (_) => gestures.cancel(),
                              child: Semantics(
                                label: 'Touchpad surface. Slide to move, tap to click.',
                                child: Center(
                                  child: Padding(
                                    padding: const EdgeInsets.all(YfSpace.xl),
                                    child: Column(
                                      mainAxisSize: MainAxisSize.min,
                                      spacing: YfSpace.s,
                                      children: [
                                        Icon(
                                          _mode == 'laser'
                                              ? Ph.target
                                              : _mode == 'air'
                                              ? Ph.compass
                                              : Ph.handSwipeRight,
                                          size: 40,
                                          color: p.accentText,
                                        ),
                                        Text(
                                          _mode == 'laser'
                                              ? 'Hold to shine laser'
                                              : _mode == 'air'
                                              ? 'Move phone in the air'
                                              : 'Slide to move',
                                          textAlign: TextAlign.center,
                                          style: YfType.heading.copyWith(color: p.ink),
                                        ),
                                        Text(
                                          _mode == 'laser'
                                              ? 'Points a bright dot on your computer'
                                              : _mode == 'air'
                                              ? 'Hold thumb here to pause'
                                              : 'Tap to click, two fingers to scroll',
                                          textAlign: TextAlign.center,
                                          style: YfType.body.copyWith(color: p.inkSoft),
                                        ),
                                      ],
                                    ),
                                  ),
                                ),
                              ),
                            ),
                          ),
                          // Right-edge scroll rail
                          Positioned(
                            right: YfSpace.m,
                            top: YfSpace.xl,
                            bottom: YfSpace.xl,
                            child: GestureDetector(
                              behavior: HitTestBehavior.opaque,
                              onVerticalDragUpdate: (d) => core.input(ScrollInput(0, d.delta.dy)),
                              child: Semantics(
                                label: 'Scroll strip',
                                child: Container(
                                  width: 24,
                                  alignment: Alignment.centerRight,
                                  child: Container(
                                    width: 4,
                                    decoration: BoxDecoration(
                                      color: p.raised,
                                      borderRadius: BorderRadius.circular(2),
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
              ),
              // Left, middle-scroll, Right buttons
              Row(
                spacing: YfSpace.m,
                children: [
                  Expanded(
                    child: _MouseButtonTile(
                      label: 'Left',
                      icon: Ph.mouseLeftClick,
                      pressed: _leftDown,
                      onDown: () {
                        setState(() => _leftDown = true);
                        core.input(const ButtonInput(MouseButton.left, down: true));
                      },
                      onUp: () {
                        setState(() => _leftDown = false);
                        core.input(const ButtonInput(MouseButton.left, down: false));
                      },
                    ),
                  ),
                  _MiddleButton(
                    pressed: _middleDown,
                    onDown: () {
                      setState(() => _middleDown = true);
                      core.input(const ButtonInput(MouseButton.middle, down: true));
                    },
                    onUp: () {
                      setState(() => _middleDown = false);
                      core.input(const ButtonInput(MouseButton.middle, down: false));
                    },
                  ),
                  Expanded(
                    child: _MouseButtonTile(
                      label: 'Right',
                      icon: Ph.mouseRightClick,
                      pressed: _rightDown,
                      onDown: () {
                        setState(() => _rightDown = true);
                        core.input(const ButtonInput(MouseButton.right, down: true));
                      },
                      onUp: () {
                        setState(() => _rightDown = false);
                        core.input(const ButtonInput(MouseButton.right, down: false));
                      },
                    ),
                  ),
                ],
              ),
              // Gesture legend matching Touchpad.png
              Wrap(
                spacing: YfSpace.l,
                runSpacing: YfSpace.s,
                children: [
                  _HintItem(icon: Ph.hand, text: '3 fingers: switch apps'),
                  _HintItem(icon: Ph.arrowsOutSimple, text: 'Pinch: zoom'),
                  _HintItem(icon: Ph.handTap, text: 'Tap, then drag: move'),
                  _HintItem(icon: Ph.arrowLineUp, text: '4 fingers: desktop'),
                ],
              ),
            ],
          );

          return YfPage(
            title: 'Touchpad',
            maxWidth: sideBySide ? 1120 : YfSize.pageMax,
            actions: [
              if (!sideBySide)
                YfIconButton(
                  icon: Ph.keyboard,
                  label: 'Open keyboard',
                  onTap: () => context.push('/keyboard'),
                ),
              YfIconButton(
                icon: Ph.slidersHorizontal,
                label: 'Touchpad settings',
                onTap: () => _openSettings(context, core, state),
              ),
            ],
            children: [
              if (sideBySide)
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  spacing: YfSpace.l,
                  children: [
                    Expanded(child: padColumn),
                    const Expanded(child: KeyboardBody()),
                  ],
                )
              else
                padColumn,
            ],
          );
        },
      ),
    );
  }
}

class _MouseButtonTile extends StatelessWidget {
  const _MouseButtonTile({
    required this.label,
    required this.icon,
    required this.pressed,
    required this.onDown,
    required this.onUp,
  });

  final String label;
  final IconData icon;
  final bool pressed;
  final VoidCallback onDown;
  final VoidCallback onUp;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      button: true,
      label: '$label click',
      child: GestureDetector(
        onTapDown: (_) => onDown(),
        onTapUp: (_) => onUp(),
        onTapCancel: onUp,
        child: Container(
          height: 56,
          decoration: BoxDecoration(
            color: pressed ? p.accentSoft : p.surface,
            borderRadius: BorderRadius.circular(YfRadii.card),
          ),
          child: Row(
            mainAxisAlignment: MainAxisAlignment.center,
            spacing: YfSpace.s,
            children: [
              Icon(icon, size: 18, color: p.ink),
              Flexible(
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: YfType.strong.copyWith(color: p.ink),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _MiddleButton extends StatelessWidget {
  const _MiddleButton({required this.pressed, required this.onDown, required this.onUp});

  final bool pressed;
  final VoidCallback onDown;
  final VoidCallback onUp;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      button: true,
      label: 'Middle click',
      child: GestureDetector(
        onTapDown: (_) => onDown(),
        onTapUp: (_) => onUp(),
        onTapCancel: onUp,
        child: Container(
          width: 52,
          height: 52,
          decoration: BoxDecoration(
            color: pressed ? p.accentSoft : p.surface,
            shape: BoxShape.circle,
          ),
          alignment: Alignment.center,
          child: Icon(Ph.mouseMiddleClick, size: 20, color: p.ink),
        ),
      ),
    );
  }
}

class _HintItem extends StatelessWidget {
  const _HintItem({required this.icon, required this.text});

  final IconData icon;
  final String text;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Row(
      mainAxisSize: MainAxisSize.min,
      spacing: YfSpace.xs,
      children: [
        Icon(icon, size: 14, color: p.accentText),
        Text(text, style: YfType.caption.copyWith(color: p.inkSoft)),
      ],
    );
  }
}

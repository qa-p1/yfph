import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/media/pad_sender.dart';

/// Virtual Xbox gamepad screen (`Gamepad.png`, always dark, G1).
class GamepadScreen extends ConsumerStatefulWidget {
  const GamepadScreen({super.key, this.layoutName = 'Racer'});

  final String layoutName;

  @override
  ConsumerState<GamepadScreen> createState() => _GamepadScreenState();
}

class _GamepadScreenState extends ConsumerState<GamepadScreen> {
  int _buttons = 0;
  Offset _leftStick = const Offset(0.28, -0.18);
  Offset _rightStick = const Offset(0.35, -0.10);
  bool _tiltAim = true;
  bool _vibration = true;
  bool _chatMic = false;
  late final PadSender _sender;

  @override
  void initState() {
    super.initState();
    _sender = PadSender(onSendPacket: (_) {});
  }

  @override
  void dispose() {
    _sender.dispose();
    super.dispose();
  }

  void _emitState() {
    final state = PadState(
      buttons: _buttons,
      lx: (_leftStick.dx * 32767).round(),
      ly: (-_leftStick.dy * 32767).round(),
      rx: (_rightStick.dx * 32767).round(),
      ry: (-_rightStick.dy * 32767).round(),
      lt: (_buttons & PadButtons.lb) != 0 ? 255 : 0,
      rt: (_buttons & PadButtons.rb) != 0 ? 255 : 0,
    );
    _sender.update(state);
    final core = ref.read(coreProvider);
    core.run(
      ChangeRole(core.now.me.id, RoleId.gamepad, {
        'buttons': state.buttons,
        'lx': state.lx,
        'ly': state.ly,
        'rx': state.rx,
        'ry': state.ry,
      }),
    );
  }

  void _setButton(int bit, bool down) {
    setState(() {
      if (down) {
        _buttons |= bit;
      } else {
        _buttons &= ~bit;
      }
    });
    _emitState();
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final ping = state.me.pingMs ?? 9;

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return Scaffold(
            backgroundColor: p.bg,
            body: SafeArea(
              child: LayoutBuilder(
                builder: (context, box) {
                  final compact = box.maxWidth < 520;
                  final content = Padding(
                    padding: const EdgeInsets.all(YfSpace.m),
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.spaceBetween,
                      spacing: YfSpace.m,
                      children: [
                        // Top shoulders + status header
                        Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          children: [
                            _ShoulderButton(
                              label: 'LT',
                              active: (_buttons & PadButtons.lb) != 0,
                              onChange: (d) => _setButton(PadButtons.lb, d),
                            ),
                            Flexible(
                              child: Wrap(
                                alignment: WrapAlignment.center,
                                crossAxisAlignment: WrapCrossAlignment.center,
                                spacing: YfSpace.s,
                                runSpacing: YfSpace.xs,
                                children: [
                                  YfIconButton(
                                    icon: Ph.x,
                                    label: 'Close gamepad',
                                    onTap: () {
                                      if (Navigator.of(context).canPop()) {
                                        Navigator.of(context).pop();
                                      }
                                    },
                                  ),
                                  Text(
                                    widget.layoutName,
                                    style: YfType.strong.copyWith(color: p.ink),
                                  ),
                                  YfPill('$ping ms', accent: true),
                                  YfIconButton(
                                    icon: Ph.slidersHorizontal,
                                    label: 'Game layouts',
                                    onTap: () => context.push('/layouts'),
                                  ),
                                ],
                              ),
                            ),
                            _ShoulderButton(
                              label: 'RT',
                              active: (_buttons & PadButtons.rb) != 0,
                              onChange: (d) => _setButton(PadButtons.rb, d),
                            ),
                          ],
                        ),

                        // LB / Select / Start / RB
                        Row(
                          mainAxisAlignment: MainAxisAlignment.spaceBetween,
                          children: [
                            _ShoulderButton(
                              label: 'LB',
                              active: (_buttons & PadButtons.lb) != 0,
                              onChange: (d) => _setButton(PadButtons.lb, d),
                            ),
                            Flexible(
                              child: Wrap(
                                alignment: WrapAlignment.center,
                                spacing: YfSpace.s,
                                runSpacing: YfSpace.xs,
                                children: [
                                  _SmallPadBtn(
                                    icon: Ph.copy,
                                    label: 'Select',
                                    onChange: (d) => _setButton(PadButtons.back, d),
                                  ),
                                  _SmallPadBtn(
                                    icon: Ph.list,
                                    label: 'Start',
                                    onChange: (d) => _setButton(PadButtons.start, d),
                                  ),
                                ],
                              ),
                            ),
                            _ShoulderButton(
                              label: 'RB',
                              active: (_buttons & PadButtons.rb) != 0,
                              onChange: (d) => _setButton(PadButtons.rb, d),
                            ),
                          ],
                        ),

                        // Feature pills
                        Wrap(
                          alignment: WrapAlignment.center,
                          spacing: YfSpace.s,
                          runSpacing: YfSpace.s,
                          children: [
                            _ToggleChip(
                              icon: Ph.deviceRotate,
                              label: _tiltAim ? 'Tilt aim on' : 'Tilt aim',
                              active: _tiltAim,
                              onTap: () => setState(() => _tiltAim = !_tiltAim),
                            ),
                            _ToggleChip(
                              icon: Ph.vibrate,
                              label: 'Vibration',
                              active: _vibration,
                              onTap: () => setState(() => _vibration = !_vibration),
                            ),
                            _ToggleChip(
                              icon: Ph.microphone,
                              label: 'Chat mic',
                              active: _chatMic,
                              onTap: () => setState(() => _chatMic = !_chatMic),
                            ),
                          ],
                        ),

                        // Main thumb controls row (adapts to portrait/narrow screens)
                        if (compact)
                          Column(
                            spacing: YfSpace.m,
                            children: [
                              Row(
                                mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                                children: [
                                  _ThumbStick(
                                    label: 'Left stick',
                                    value: _leftStick,
                                    size: 112,
                                    onChanged: (o) {
                                      setState(() => _leftStick = o);
                                      _emitState();
                                    },
                                  ),
                                  _FaceDiamond(
                                    buttons: _buttons,
                                    buttonSize: 44,
                                    onButton: _setButton,
                                  ),
                                ],
                              ),
                              Row(
                                mainAxisAlignment: MainAxisAlignment.spaceEvenly,
                                children: [
                                  _DpadCluster(onButton: _setButton),
                                  _ThumbStick(
                                    label: 'Right stick',
                                    value: _rightStick,
                                    size: 96,
                                    onChanged: (o) {
                                      setState(() => _rightStick = o);
                                      _emitState();
                                    },
                                  ),
                                ],
                              ),
                            ],
                          )
                        else
                          Row(
                            mainAxisAlignment: MainAxisAlignment.spaceAround,
                            crossAxisAlignment: CrossAxisAlignment.center,
                            children: [
                              _ThumbStick(
                                label: 'Left stick',
                                value: _leftStick,
                                size: 132,
                                onChanged: (o) {
                                  setState(() => _leftStick = o);
                                  _emitState();
                                },
                              ),
                              _DpadCluster(onButton: _setButton),
                              _ThumbStick(
                                label: 'Right stick',
                                value: _rightStick,
                                size: 112,
                                onChanged: (o) {
                                  setState(() => _rightStick = o);
                                  _emitState();
                                },
                              ),
                              _FaceDiamond(buttons: _buttons, buttonSize: 52, onButton: _setButton),
                            ],
                          ),
                      ],
                    ),
                  );
                  return SingleChildScrollView(child: content);
                },
              ),
            ),
          );
        },
      ),
    );
  }
}

class _ShoulderButton extends StatelessWidget {
  const _ShoulderButton({required this.label, required this.active, required this.onChange});

  final String label;
  final bool active;
  final ValueChanged<bool> onChange;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      button: true,
      label: label,
      child: GestureDetector(
        onTapDown: (_) => onChange(true),
        onTapUp: (_) => onChange(false),
        onTapCancel: () => onChange(false),
        child: Container(
          width: 84,
          constraints: const BoxConstraints(minHeight: YfSize.minTap),
          padding: const EdgeInsets.symmetric(horizontal: YfSpace.m, vertical: YfSpace.s),
          decoration: BoxDecoration(
            color: active ? p.accent : p.surface,
            borderRadius: BorderRadius.circular(YfRadii.quiet),
          ),
          alignment: Alignment.center,
          child: Text(label, style: YfType.strong.copyWith(color: active ? p.onAccent : p.ink)),
        ),
      ),
    );
  }
}

class _SmallPadBtn extends StatelessWidget {
  const _SmallPadBtn({required this.icon, required this.label, required this.onChange});

  final IconData icon;
  final String label;
  final ValueChanged<bool> onChange;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      button: true,
      label: label,
      child: GestureDetector(
        onTapDown: (_) => onChange(true),
        onTapUp: (_) => onChange(false),
        onTapCancel: () => onChange(false),
        child: Container(
          constraints: const BoxConstraints(minHeight: YfSize.minTap),
          padding: const EdgeInsets.symmetric(horizontal: YfSpace.m, vertical: YfSpace.s),
          decoration: BoxDecoration(
            color: p.surface,
            borderRadius: BorderRadius.circular(YfRadii.quiet),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.xs,
            children: [
              Icon(icon, size: 16, color: p.ink),
              Text(label, style: YfType.strong.copyWith(color: p.ink)),
            ],
          ),
        ),
      ),
    );
  }
}

class _ToggleChip extends StatelessWidget {
  const _ToggleChip({
    required this.icon,
    required this.label,
    required this.active,
    required this.onTap,
  });

  final IconData icon;
  final String label;
  final bool active;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPress(
      onTap: onTap,
      selected: active,
      radius: YfRadii.pill,
      color: active ? p.accentSoft : p.surface,
      child: ConstrainedBox(
        constraints: const BoxConstraints(minHeight: YfSize.minTap),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: YfSpace.m),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: YfSpace.xs,
            children: [
              Icon(icon, size: 16, color: active ? p.accentText : p.inkSoft),
              Text(label, style: YfType.caption.copyWith(color: active ? p.accentText : p.inkSoft)),
            ],
          ),
        ),
      ),
    );
  }
}

class _ThumbStick extends StatelessWidget {
  const _ThumbStick({
    required this.label,
    required this.value,
    required this.size,
    required this.onChanged,
  });

  final String label;
  final Offset value;
  final double size;
  final ValueChanged<Offset> onChanged;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final radius = size / 2;
    final knob = size * 0.44;
    void update(Offset local) {
      final rel = Offset(
        (local.dx - radius) / (radius * 0.7),
        (local.dy - radius) / (radius * 0.7),
      );
      final dist = rel.distance;
      final clamped = dist > 1.0 ? rel / dist : rel;
      onChanged(clamped);
    }

    return Semantics(
      label: label,
      child: GestureDetector(
        onPanDown: (d) => update(d.localPosition),
        onPanUpdate: (d) => update(d.localPosition),
        onPanEnd: (_) => onChanged(Offset.zero),
        onPanCancel: () => onChanged(Offset.zero),
        child: Container(
          width: size,
          height: size,
          decoration: BoxDecoration(color: p.surface, shape: BoxShape.circle),
          child: Stack(
            children: [
              Positioned(
                left: radius - knob / 2 + value.dx * radius * 0.42,
                top: radius - knob / 2 + value.dy * radius * 0.42,
                child: Container(
                  width: knob,
                  height: knob,
                  decoration: BoxDecoration(color: p.accent, shape: BoxShape.circle),
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _DpadCluster extends StatelessWidget {
  const _DpadCluster({required this.onButton});

  final void Function(int bit, bool down) onButton;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    Widget dir(IconData icon, String label, int bit) => Semantics(
      button: true,
      label: label,
      child: GestureDetector(
        onTapDown: (_) => onButton(bit, true),
        onTapUp: (_) => onButton(bit, false),
        onTapCancel: () => onButton(bit, false),
        child: Container(
          width: YfSize.minTap,
          height: YfSize.minTap,
          decoration: BoxDecoration(color: p.surface, shape: BoxShape.circle),
          child: Icon(icon, size: 18, color: p.ink),
        ),
      ),
    );

    return Column(
      mainAxisSize: MainAxisSize.min,
      spacing: YfSpace.xs,
      children: [
        dir(Ph.caretUp, 'D-pad up', PadButtons.dpadUp),
        Row(
          mainAxisSize: MainAxisSize.min,
          spacing: YfSpace.xxl,
          children: [
            dir(Ph.caretLeft, 'D-pad left', PadButtons.dpadLeft),
            dir(Ph.caretRight, 'D-pad right', PadButtons.dpadRight),
          ],
        ),
        dir(Ph.caretDown, 'D-pad down', PadButtons.dpadDown),
      ],
    );
  }
}

class _FaceDiamond extends StatelessWidget {
  const _FaceDiamond({required this.buttons, required this.buttonSize, required this.onButton});

  final int buttons;
  final double buttonSize;
  final void Function(int bit, bool down) onButton;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    Widget btn(String label, Color bg, Color fg, int bit) => Semantics(
      button: true,
      label: 'Button $label',
      child: GestureDetector(
        onTapDown: (_) => onButton(bit, true),
        onTapUp: (_) => onButton(bit, false),
        onTapCancel: () => onButton(bit, false),
        child: Container(
          width: buttonSize,
          height: buttonSize,
          decoration: BoxDecoration(color: bg, shape: BoxShape.circle),
          alignment: Alignment.center,
          child: Text(label, style: YfType.strong.copyWith(color: fg)),
        ),
      ),
    );

    return Column(
      mainAxisSize: MainAxisSize.min,
      spacing: YfSpace.xs,
      children: [
        btn('Y', YfSwatch.sun.color, YfSwatch.sun.on, PadButtons.y),
        Row(
          mainAxisSize: MainAxisSize.min,
          spacing: YfSpace.xl,
          children: [
            btn('X', p.accent, p.onAccent, PadButtons.x),
            btn('B', YfSwatch.brick.color, YfSwatch.brick.on, PadButtons.b),
          ],
        ),
        btn('A', YfSwatch.pine.color, YfSwatch.pine.on, PadButtons.a),
      ],
    );
  }
}

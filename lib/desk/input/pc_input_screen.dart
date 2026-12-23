import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Computer Keys, Mouse, Edge Switching, Global Hotkeys, and Gamepads screen (`PCInput.png`).
class PcInputScreen extends ConsumerStatefulWidget {
  const PcInputScreen({super.key, this.takenHotkeys = const {'Ctrl Alt Delete', 'Cmd Q'}});

  final Set<String> takenHotkeys;

  @override
  ConsumerState<PcInputScreen> createState() => _PcInputScreenState();
}

class _PcInputScreenState extends ConsumerState<PcInputScreen> {
  bool _xboxStyle = true;
  double _speed = 55;
  double _scrolling = 40;
  bool _naturalScroll = true;
  bool _unlockFromPhone = false;
  String? _recordingHotkeyId;
  String? _conflictMessage;

  final Map<String, String> _hotkeys = {
    'mute': 'Ctrl Alt M',
    'camera': 'Ctrl Alt V',
    'next_cam': 'Ctrl Alt C',
    'ring': 'Ctrl Alt R',
    'stop_all': 'Ctrl Alt X',
  };

  static const _hotkeyMeta = <(String, String, IconData)>[
    ('mute', 'Mute yfph Mic', Ph.microphoneSlash),
    ('camera', 'Camera on or off', Ph.videoCamera),
    ('next_cam', 'Next camera', Ph.squaresFour),
    ('ring', 'Ring my phone', Ph.bell),
    ('stop_all', 'Stop all', Ph.stop),
  ];

  void _recordKey(CoreApi core, KeyEvent event) {
    if (_recordingHotkeyId == null || event is! KeyDownEvent) return;
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.controlLeft ||
        key == LogicalKeyboardKey.controlRight ||
        key == LogicalKeyboardKey.altLeft ||
        key == LogicalKeyboardKey.altRight ||
        key == LogicalKeyboardKey.shiftLeft ||
        key == LogicalKeyboardKey.shiftRight ||
        key == LogicalKeyboardKey.metaLeft ||
        key == LogicalKeyboardKey.metaRight) {
      return;
    }
    final parts = <String>[
      if (HardwareKeyboard.instance.isControlPressed) 'Ctrl',
      if (HardwareKeyboard.instance.isAltPressed) 'Alt',
      if (HardwareKeyboard.instance.isShiftPressed) 'Shift',
      if (HardwareKeyboard.instance.isMetaPressed) 'Cmd',
      key.keyLabel.isEmpty ? 'Key' : key.keyLabel.toUpperCase(),
    ];
    final combo = parts.join(' ');
    final id = _recordingHotkeyId!;
    if (widget.takenHotkeys.contains(combo) ||
        _hotkeys.entries.any((e) => e.key != id && e.value == combo)) {
      setState(() {
        _conflictMessage = '$combo is already used by another app or shortcut.';
        _recordingHotkeyId = null;
      });
      return;
    }
    setState(() {
      _hotkeys[id] = combo;
      _conflictMessage = null;
      _recordingHotkeyId = null;
    });
    core.run(SaveSettings({'hotkeys': Map<String, String>.of(_hotkeys)}));
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;
    final inputSetup = state.setup
        .where((s) => s.id == 'input' && s.state != SetupState.ok)
        .firstOrNull;
    final phones = state.devices.where((d) => d.kind.isPhone).toList();

    final edgeCard = YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('One keyboard, all your devices', style: YfType.title.copyWith(color: p.ink)),
          Text(
            'Push the pointer past the edge of the screen and it moves to the next device.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
          Container(
            padding: const EdgeInsets.all(YfSpace.l),
            decoration: BoxDecoration(
              color: p.raised,
              borderRadius: BorderRadius.circular(YfRadii.card),
            ),
            child: FittedBox(
              fit: BoxFit.scaleDown,
              child: Row(
                mainAxisAlignment: MainAxisAlignment.center,
                spacing: YfSpace.m,
                children: [
                  _EdgeBox(label: 'Desk PC', width: 140, height: 100, dark: true),
                  Icon(Ph.arrowRight, size: 18, color: p.accentText),
                  _EdgeBox(label: 'MacBook', width: 96, height: 76),
                  Icon(Ph.arrowRight, size: 18, color: p.accentText),
                  _EdgeBox(label: 'Phone', width: 48, height: 96),
                ],
              ),
            ),
          ),
          Text(
            'Typing on a phone this way is Android only.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        ],
      ),
    );

    final hotkeysCard = YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Hotkeys', style: YfType.title.copyWith(color: p.ink)),
          if (_conflictMessage != null)
            Text(_conflictMessage!, style: YfType.caption.copyWith(color: p.warn)),
          for (final h in _hotkeyMeta)
            YfRow(
              icon: h.$3,
              title: h.$2,
              trailing: YfPress(
                onTap: () =>
                    setState(() => _recordingHotkeyId = _recordingHotkeyId == h.$1 ? null : h.$1),
                radius: YfRadii.chip,
                color: _recordingHotkeyId == h.$1 ? p.accent : p.raised,
                label: 'Record hotkey for ${h.$2}',
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: YfSpace.m, vertical: YfSpace.xs),
                  child: Text(
                    _recordingHotkeyId == h.$1 ? 'Press keys…' : _hotkeys[h.$1]!,
                    style: YfType.caption.copyWith(
                      color: _recordingHotkeyId == h.$1 ? p.onAccent : p.ink,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
                ),
              ),
            ),
        ],
      ),
    );

    final gamepadsCard = YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Gamepads', style: YfType.title.copyWith(color: p.ink)),
          for (var i = 0; i < (phones.isEmpty ? 1 : phones.take(2).length); i++)
            YfRow(
              icon: i == 0 ? Ph.gameController : Ph.steeringWheel,
              title: 'Player ${i + 1}, ${phones.isEmpty ? 'My phone' : phones[i].name}',
              detail: i == 0 ? 'Racer layout' : 'Wheel',
              trailing: const YfPill('Connected', accent: true),
            ),
          YfSwitchRow(
            icon: Ph.gameController,
            title: 'Show as an Xbox-style controller',
            value: _xboxStyle,
            onChanged: (v) {
              setState(() => _xboxStyle = v);
              core.run(SaveSettings({'gamepad_xbox': v}));
            },
          ),
        ],
      ),
    );

    final touchpadCard = YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Phone touchpad', style: YfType.title.copyWith(color: p.ink)),
          YfSliderRow(
            label: 'Speed',
            value: _speed,
            onChanged: (v) {
              setState(() => _speed = v);
              core.run(SaveSettings({'touchpad_speed': v / 50}));
            },
          ),
          YfSliderRow(
            label: 'Scrolling',
            value: _scrolling,
            onChanged: (v) {
              setState(() => _scrolling = v);
              core.run(SaveSettings({'touchpad_scroll': v / 50}));
            },
          ),
          YfSwitchRow(
            icon: Ph.arrowsDownUp,
            title: 'Natural scrolling',
            value: _naturalScroll,
            onChanged: (v) {
              setState(() => _naturalScroll = v);
              core.run(SaveSettings({'touchpad_natural': v}));
            },
          ),
          YfSwitchRow(
            icon: Ph.fingerprint,
            title: 'Unlock this PC from my phone',
            detail: 'Needs a fingerprint',
            value: _unlockFromPhone,
            onChanged: (v) {
              setState(() => _unlockFromPhone = v);
              core.run(SaveSettings({'unlock_from_phone': v}));
            },
          ),
        ],
      ),
    );

    return KeyboardListener(
      focusNode: FocusNode(),
      autofocus: _recordingHotkeyId != null,
      onKeyEvent: (e) => _recordKey(core, e),
      child: YfPage(
        title: 'Keys and mouse',
        back: false,
        maxWidth: 1120,
        actions: const [YfPill('Phone keyboard and touchpad ready', accent: true)],
        children: [
          if (inputSetup != null)
            YfCard(
              child: YfRow(
                icon: Ph.keyboard,
                title: inputSetup.title,
                detail: inputSetup.why,
                trailing: InlineButton(
                  label: 'Set up',
                  primary: true,
                  onTap: () => core.run(const RunSetup('input')),
                ),
              ),
            ),
          LayoutBuilder(
            builder: (context, c) {
              if (c.maxWidth < 740) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.cards,
                  children: [edgeCard, hotkeysCard, gamepadsCard, touchpadCard],
                );
              }
              return Column(
                spacing: YfSpace.cards,
                children: [
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: YfSpace.cards,
                    children: [
                      Expanded(child: edgeCard),
                      Expanded(child: hotkeysCard),
                    ],
                  ),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: YfSpace.cards,
                    children: [
                      Expanded(child: gamepadsCard),
                      Expanded(child: touchpadCard),
                    ],
                  ),
                ],
              );
            },
          ),
        ],
      ),
    );
  }
}

class _EdgeBox extends StatelessWidget {
  const _EdgeBox({
    required this.label,
    required this.width,
    required this.height,
    this.dark = false,
  });

  final String label;
  final double width;
  final double height;
  final bool dark;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Container(
      width: width,
      height: height,
      decoration: BoxDecoration(
        color: dark ? YfSwatch.night.color : p.accent,
        borderRadius: BorderRadius.circular(YfRadii.card),
      ),
      alignment: Alignment.center,
      child: Text(
        label,
        style: YfType.caption.copyWith(color: p.onAccent, fontWeight: FontWeight.w600),
      ),
    );
  }
}

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/type_sync.dart';
import 'package:yfph/ui/parts.dart';

/// Full-featured remote keyboard screen (`Keyboard.png`, always dark).
class KeyboardScreen extends ConsumerWidget {
  const KeyboardScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: YfPage(
        title: 'Keyboard',
        actions: [
          YfIconButton(
            icon: Ph.cursorClick,
            label: 'Open touchpad',
            onTap: () => context.push('/touchpad'),
          ),
        ],
        children: const [KeyboardBody()],
      ),
    );
  }
}

/// Reusable keyboard body (used standalone in [KeyboardScreen] and beside touchpad on tablets).
class KeyboardBody extends ConsumerStatefulWidget {
  const KeyboardBody({super.key});

  @override
  ConsumerState<KeyboardBody> createState() => _KeyboardBodyState();
}

class _KeyboardBodyState extends ConsumerState<KeyboardBody> {
  final _sync = const TypeSync();
  late final TextEditingController _controller;
  String _lastSynced = 'Meet at the usual place at 6';
  String _shortcutSet = 'photo';
  String _padMode = 'letters';
  bool _ctrl = false;
  bool _alt = false;
  bool _win = false;
  bool _shift = false;
  Timer? _repeatDelay;
  Timer? _repeatTicker;

  static const _shortcutSets = <String, List<(String, IconData, List<int>)>>{
    'photo': [
      ('Undo', Ph.arrowUUpLeft, [0xE0, 0x1D]),
      ('Brush', Ph.paintBrush, [0x05]),
      ('Select', Ph.selection, [0x10]),
      ('Layer', Ph.stack, [0xE0, 0xE1, 0x11]),
      ('Zoom', Ph.magnifyingGlassPlus, [0x1D]),
      ('Eraser', Ph.eraser, [0x08]),
      ('Colour', Ph.eyedropper, [0x0C]),
      ('Save', Ph.floppyDisk, [0xE0, 0x16]),
    ],
    'browser': [
      ('New tab', Ph.plus, [0xE0, 0x17]),
      ('Close', Ph.x, [0xE0, 0x1A]),
      ('Reload', Ph.arrowClockwise, [0xE0, 0x15]),
      ('Find', Ph.magnifyingGlass, [0xE0, 0x09]),
      ('Back', Ph.arrowLeft, [0xE2, 0x50]),
      ('Forward', Ph.arrowRight, [0xE2, 0x4F]),
      ('URL', Ph.globe, [0xE0, 0x0F]),
      ('Reopen', Ph.arrowUUpLeft, [0xE0, 0xE1, 0x17]),
    ],
    'code': [
      ('Palette', Ph.terminal, [0xE0, 0xE1, 0x13]),
      ('Find', Ph.magnifyingGlass, [0xE0, 0x09]),
      ('Format', Ph.magicWand, [0xE1, 0xE2, 0x09]),
      ('Comment', Ph.code, [0xE0, 0x38]),
      ('Undo', Ph.arrowUUpLeft, [0xE0, 0x1D]),
      ('Save', Ph.floppyDisk, [0xE0, 0x16]),
      ('Build', Ph.hammer, [0xE0, 0xE1, 0x05]),
      ('Term', Ph.terminalWindow, [0xE0, 0x35]),
    ],
  };

  @override
  void initState() {
    super.initState();
    _controller = TextEditingController(text: _lastSynced);
  }

  @override
  void dispose() {
    _stopRepeat();
    _controller.dispose();
    super.dispose();
  }

  void _stopRepeat() {
    _repeatDelay?.cancel();
    _repeatTicker?.cancel();
    _repeatDelay = null;
    _repeatTicker = null;
  }

  void _onTextChanged(CoreApi core, String value) {
    final diff = _sync.change(_lastSynced, value);
    _lastSynced = value;
    if (diff != null) {
      core.input(TextInput(diff.text, back: diff.back));
    }
  }

  void _sendKeyTap(CoreApi core, int hid) {
    final mods = <int>[if (_ctrl) 0xE0, if (_shift) 0xE1, if (_alt) 0xE2, if (_win) 0xE3];
    if (mods.isNotEmpty) {
      core.input(ComboInput([...mods, hid]));
      setState(() {
        _ctrl = false;
        _shift = false;
        _alt = false;
        _win = false;
      });
    } else {
      core.input(KeyInput(hid, down: true));
      core.input(KeyInput(hid, down: false));
    }
  }

  void _startRepeatingKey(CoreApi core, VoidCallback action) {
    _stopRepeat();
    action();
    // Spec S6: keys repeat after 400 ms, at 25 a second (40 ms period).
    _repeatDelay = Timer(const Duration(milliseconds: 400), () {
      _repeatTicker = Timer.periodic(const Duration(milliseconds: 40), (_) => action());
    });
  }

  void _typeChar(CoreApi core, String ch) {
    final out = _shift ? ch.toUpperCase() : ch;
    if (_ctrl || _alt || _win) {
      final hid = _letterHid(ch);
      if (hid != null) {
        _sendKeyTap(core, hid);
        return;
      }
    }
    final next = '${_controller.text}$out';
    _controller.text = next;
    _controller.selection = TextSelection.collapsed(offset: next.length);
    _onTextChanged(core, next);
    if (_shift) setState(() => _shift = false);
  }

  void _backspace(CoreApi core) {
    final clusters = TypeSync.splitGraphemes(_controller.text);
    if (clusters.isEmpty) {
      core.input(const KeyInput(0x2A, down: true));
      core.input(const KeyInput(0x2A, down: false));
      return;
    }
    final next = clusters.sublist(0, clusters.length - 1).join();
    _controller.text = next;
    _controller.selection = TextSelection.collapsed(offset: next.length);
    _onTextChanged(core, next);
  }

  static int? _letterHid(String ch) {
    final lower = ch.toLowerCase();
    if (lower.length != 1) return null;
    final code = lower.codeUnitAt(0);
    if (code >= 0x61 && code <= 0x7A) return 0x04 + (code - 0x61);
    return null;
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;
    final pcName =
        state.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.name ?? 'Desk PC';
    final shortcuts = _shortcutSets[_shortcutSet] ?? _shortcutSets['photo']!;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.blocks,
      children: [
        // Live text input box synced with TypeSync
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: YfSpace.xs,
            children: [
              Text('Typing on $pcName', style: YfType.caption.copyWith(color: p.inkSoft)),
              TextField(
                key: const ValueKey('keyboard_text_field'),
                controller: _controller,
                style: YfType.heading.copyWith(color: p.ink),
                onChanged: (v) => _onTextChanged(core, v),
                decoration: const InputDecoration(
                  filled: false,
                  contentPadding: EdgeInsets.zero,
                  border: InputBorder.none,
                  focusedBorder: InputBorder.none,
                  hintText: 'Start typing...',
                ),
              ),
            ],
          ),
        ),
        YfSection('Shortcuts', note: 'Follow the open app'),
        YfChips<String>(
          scroll: true,
          choices: const [
            YfChoice('photo', 'Photo editor', icon: Ph.image),
            YfChoice('browser', 'Browser', icon: Ph.browser),
            YfChoice('code', 'Code', icon: Ph.code),
          ],
          value: _shortcutSet,
          onChanged: (v) => setState(() => _shortcutSet = v),
        ),
        // 4x2 shortcut tiles
        for (var row = 0; row < 2; row++)
          Row(
            spacing: YfSpace.s,
            children: [
              for (var col = 0; col < 4; col++)
                Expanded(
                  child: YfPress(
                    onTap: () => core.input(ComboInput(shortcuts[row * 4 + col].$3)),
                    radius: YfRadii.card,
                    color: p.surface,
                    label: shortcuts[row * 4 + col].$1,
                    child: Padding(
                      padding: const EdgeInsets.symmetric(
                        vertical: YfSpace.m,
                        horizontal: YfSpace.xs,
                      ),
                      child: Column(
                        spacing: YfSpace.xs,
                        children: [
                          Icon(shortcuts[row * 4 + col].$2, size: 20, color: p.accentText),
                          Text(
                            shortcuts[row * 4 + col].$1,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.caption.copyWith(color: p.ink),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
            ],
          ),
        YfSegmented<String>(
          values: const ['letters', 'numpad', 'media'],
          labels: const ['Letters', 'Numpad', 'Media'],
          value: _padMode,
          onChanged: (v) => setState(() => _padMode = v),
        ),
        if (_padMode == 'letters') ...[
          KeyRow(
            keys: const [
              KeyItem(id: 'esc', label: 'Esc', hidCode: 0x29),
              KeyItem(id: 'tab', label: 'Tab', hidCode: 0x2B),
              KeyItem(id: 'ctrl', label: 'Ctrl', hidCode: 0xE0),
              KeyItem(id: 'alt', label: 'Alt', hidCode: 0xE2),
              KeyItem(id: 'win', label: 'Win', hidCode: 0xE3),
              KeyItem(id: 'del', label: 'Del', hidCode: 0x4C),
            ],
            active: {if (_ctrl) 'ctrl', if (_alt) 'alt', if (_win) 'win'},
            onTap: (k) {
              switch (k.id) {
                case 'ctrl':
                  setState(() => _ctrl = !_ctrl);
                case 'alt':
                  setState(() => _alt = !_alt);
                case 'win':
                  setState(() => _win = !_win);
                default:
                  if (k.hidCode != null) _sendKeyTap(core, k.hidCode!);
              }
            },
          ),
          _buildLetterRow(core, 'QWERTYUIOP'),
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: YfSpace.m),
            child: _buildLetterRow(core, 'ASDFGHJKL'),
          ),
          Row(
            spacing: YfSpace.xs,
            children: [
              _RepeatKey(
                label: 'Shift',
                icon: Ph.arrowFatUp,
                active: _shift,
                flex: 14,
                onDown: () => setState(() => _shift = !_shift),
                onUp: () {},
              ),
              for (final ch in 'ZXCVBNM'.split(''))
                _RepeatKey(
                  label: ch,
                  onDown: () => _startRepeatingKey(core, () => _typeChar(core, ch.toLowerCase())),
                  onUp: _stopRepeat,
                ),
              _RepeatKey(
                label: 'Backspace',
                icon: Ph.backspace,
                flex: 14,
                onDown: () => _startRepeatingKey(core, () => _backspace(core)),
                onUp: _stopRepeat,
              ),
            ],
          ),
          Row(
            spacing: YfSpace.xs,
            children: [
              _RepeatKey(
                label: 'Space',
                display: 'English',
                flex: 50,
                onDown: () => _startRepeatingKey(core, () => _typeChar(core, ' ')),
                onUp: _stopRepeat,
              ),
              _RepeatKey(
                label: 'Enter',
                icon: Ph.keyReturn,
                accent: true,
                flex: 22,
                onDown: () => _sendKeyTap(core, 0x28),
                onUp: () {},
              ),
            ],
          ),
        ] else if (_padMode == 'numpad') ...[
          for (final row in const [
            ['7', '8', '9', '/'],
            ['4', '5', '6', '*'],
            ['1', '2', '3', '-'],
            ['0', '.', '=', '+'],
          ])
            Row(
              spacing: YfSpace.s,
              children: [
                for (final key in row)
                  Expanded(
                    child: YfPress(
                      onTap: () => _typeChar(core, key),
                      radius: YfRadii.chip,
                      color: p.surface,
                      label: 'Numpad $key',
                      child: SizedBox(
                        height: 48,
                        child: Center(
                          child: Text(key, style: YfType.heading.copyWith(color: p.ink)),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
        ] else ...[
          Row(
            spacing: YfSpace.s,
            children: [
              Expanded(
                child: YfQuietButton(
                  label: 'Previous',
                  icon: Ph.skipBack,
                  onPage: true,
                  onTap: () => core.input(const MediaInput(MediaKey.prev)),
                ),
              ),
              Expanded(
                child: YfPrimaryButton(
                  label: 'Play / Pause',
                  icon: Ph.playPause,
                  onTap: () => core.input(const MediaInput(MediaKey.play)),
                ),
              ),
              Expanded(
                child: YfQuietButton(
                  label: 'Next',
                  icon: Ph.skipForward,
                  onPage: true,
                  onTap: () => core.input(const MediaInput(MediaKey.next)),
                ),
              ),
            ],
          ),
          Row(
            spacing: YfSpace.s,
            children: [
              Expanded(
                child: YfQuietButton(
                  label: 'Mute',
                  icon: Ph.speakerSlash,
                  onPage: true,
                  onTap: () => core.input(const MediaInput(MediaKey.mute)),
                ),
              ),
              Expanded(
                child: YfQuietButton(
                  label: 'Quieter',
                  icon: Ph.speakerLow,
                  onPage: true,
                  onTap: () => core.input(const MediaInput(MediaKey.down)),
                ),
              ),
              Expanded(
                child: YfQuietButton(
                  label: 'Louder',
                  icon: Ph.speakerHigh,
                  onPage: true,
                  onTap: () => core.input(const MediaInput(MediaKey.up)),
                ),
              ),
            ],
          ),
        ],
      ],
    );
  }

  Widget _buildLetterRow(CoreApi core, String letters) {
    return Row(
      spacing: YfSpace.xs,
      children: [
        for (final ch in letters.split(''))
          _RepeatKey(
            label: ch,
            onDown: () => _startRepeatingKey(core, () => _typeChar(core, ch.toLowerCase())),
            onUp: _stopRepeat,
          ),
      ],
    );
  }
}

class _RepeatKey extends StatelessWidget {
  const _RepeatKey({
    required this.label,
    required this.onDown,
    required this.onUp,
    this.display,
    this.icon,
    this.active = false,
    this.accent = false,
    this.flex = 10,
  });

  final String label;
  final String? display;
  final IconData? icon;
  final bool active;
  final bool accent;
  final int flex;
  final VoidCallback onDown;
  final VoidCallback onUp;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final bg = accent ? p.accent : (active ? p.accentSoft : p.surface);
    final fg = accent ? p.onAccent : (active ? p.accentText : p.ink);
    return Expanded(
      flex: flex,
      child: Semantics(
        button: true,
        label: label,
        child: GestureDetector(
          onTapDown: (_) => onDown(),
          onTapUp: (_) => onUp(),
          onTapCancel: onUp,
          child: Container(
            height: 44,
            decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(YfRadii.chip)),
            alignment: Alignment.center,
            child: icon != null
                ? Icon(icon, size: 18, color: fg)
                : FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 2),
                      child: Text(display ?? label, style: YfType.strong.copyWith(color: fg)),
                    ),
                  ),
          ),
        ),
      ),
    );
  }
}

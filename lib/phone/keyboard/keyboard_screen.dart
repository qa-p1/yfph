import 'dart:async';

import 'package:flutter/services.dart' hide TextInput;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/shortcuts.dart';
import 'package:yfph/ui/parts.dart';

/// Types on the computer, or on the Bluetooth device in use (`Keyboard.png`, always dark).
class KeyboardScreen extends StatelessWidget {
  const KeyboardScreen({super.key});

  @override
  Widget build(BuildContext context) => Theme(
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

/// The keyboard without its page, also beside the touchpad on tablets.
class KeyboardBody extends ConsumerStatefulWidget {
  const KeyboardBody({super.key});

  @override
  ConsumerState<KeyboardBody> createState() => _KeyboardBodyState();
}

class _KeyboardBodyState extends ConsumerState<KeyboardBody> {
  late final CoreApi _core = ref.read(coreProvider);
  late final _live = LiveTyping(_core);
  final _focus = FocusNode();
  String _pad = 'letters';

  /// Null follows the program in front.
  String? _set;

  @override
  void dispose() {
    _focus.dispose();
    _live.dispose();
    super.dispose();
  }

  /// Sets that fit many programs, by the one they are taken from.
  static const _sets = [
    ('photoshop', 'Photo editor', Ph.image),
    ('chrome', 'Browser', Ph.browser),
    ('vscode', 'Code', Ph.code),
  ];

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final to = ref.typesOn;
    final live = ref.live;
    final kind = live.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.kind;
    final bluetooth = ref.watch(bluetoothProvider).inUse != null;
    final book = ref.watch(shortcutBookProvider).value;
    final front = bluetooth ? null : book?.inFront(live.computer);
    final set = _set ?? (front == null ? 'all' : 'front');
    final keys = switch (set) {
      'front' => front?.on(kind),
      'all' => null,
      _ => book?.byId(set)?.on(kind),
    };

    return ListenableBuilder(
      listenable: _live,
      builder: (context, _) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.blocks,
        children: [
          YfCard(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.xs,
              children: [
                Text(
                  to == null ? 'Not connected' : 'Typing on $to',
                  style: YfType.caption.copyWith(color: p.inkSoft),
                ),
                LiveField(
                  live: _live,
                  focusNode: _focus,
                  hint: 'Tap for your own keyboard',
                  style: YfType.heading.copyWith(color: p.ink),
                  decoration: const InputDecoration(
                    filled: false,
                    contentPadding: EdgeInsets.zero,
                    border: InputBorder.none,
                    enabledBorder: InputBorder.none,
                    focusedBorder: InputBorder.none,
                  ),
                ),
              ],
            ),
          ),
          YfSection('Shortcuts', note: front == null ? null : 'Follow the open app'),
          YfChips<String>(
            scroll: true,
            choices: [
              if (front != null) YfChoice('front', front.name, icon: Ph.appWindow),
              const YfChoice('all', 'Everywhere', icon: Ph.command),
              for (final (id, name, icon) in _sets) YfChoice(id, name, icon: icon),
            ],
            value: set,
            onChanged: (v) => setState(() => _set = v == 'front' ? null : v),
          ),
          ShortcutTiles(
            keys: keys == null || keys.isEmpty ? everywhere(kind) : keys,
            onTap: (codes) => _core.input(ComboInput(codes)),
          ),
          YfSegmented<String>(
            values: const ['letters', 'keys', 'numpad', 'media'],
            labels: const ['Letters', 'Keys', 'Numpad', 'Media'],
            value: _pad,
            onChanged: (v) => setState(() => _pad = v),
          ),
          ...switch (_pad) {
            'keys' => _moreKeys(kind),
            'numpad' => _numpad(),
            'media' => _media(),
            _ => _letters(kind),
          },
          if (bluetooth)
            ValueListenableBuilder(
              valueListenable: ref.read(bluetoothProvider.notifier).keyboard.notTyped,
              builder: (context, missing, _) => missing.isEmpty
                  ? const SizedBox.shrink()
                  : Text(
                      'Over Bluetooth only the letters of an English keyboard work. Left out: '
                      '${missing.join(' ')}',
                      style: YfType.caption.copyWith(color: p.warn),
                    ),
            ),
        ],
      ),
    );
  }

  KeyRow _row(List<KeyItem> keys) => KeyRow(
    keys: keys,
    active: {for (final m in _live.mods) '$m'},
    locked: {for (final m in _live.locked) '$m'},
    onTap: (k) => k.hidCode == null ? _live.tapMod(int.parse(k.id)) : _live.key(k.hidCode!),
    onLongPress: (k) => k.hidCode == null ? _live.lockMod(int.parse(k.id)) : _live.key(k.hidCode!),
  );

  List<Widget> _letters(DeviceKind? kind) {
    final mac = kind == DeviceKind.macos;
    final upper = _live.mods.contains(Hid.shift);
    Widget letters(String row) => Row(
      spacing: YfSpace.xs,
      children: [
        for (final ch in row.split(''))
          _Key(label: upper ? ch.toUpperCase() : ch, onTap: () => _live.type(ch)),
      ],
    );
    return [
      _row([
        const KeyItem(id: 'esc', label: 'Esc', hidCode: Hid.escape),
        const KeyItem(id: 'tab', label: 'Tab', hidCode: Hid.tab),
        KeyItem(id: '${Hid.ctrl}', label: mac ? 'Control' : 'Ctrl'),
        KeyItem(id: '${Hid.alt}', label: mac ? 'Option' : 'Alt'),
        KeyItem(id: '${Hid.win}', label: mac ? 'Cmd' : 'Win'),
        const KeyItem(id: 'del', label: 'Del', hidCode: Hid.delete),
      ]),
      letters('qwertyuiop'),
      Padding(
        padding: const EdgeInsets.symmetric(horizontal: YfSpace.m),
        child: letters('asdfghjkl'),
      ),
      Row(
        spacing: YfSpace.xs,
        children: [
          _Key(
            label: _live.locked.contains(Hid.shift) ? 'Shift, locked' : 'Shift',
            icon: Ph.arrowFatUp,
            active: upper,
            flex: 14,
            repeats: false,
            onTap: () => _live.tapMod(Hid.shift),
            onHold: () => _live.lockMod(Hid.shift),
          ),
          for (final ch in 'zxcvbnm'.split(''))
            _Key(label: upper ? ch.toUpperCase() : ch, onTap: () => _live.type(ch)),
          _Key(label: 'Backspace', icon: Ph.backspace, flex: 14, onTap: _live.backspace),
        ],
      ),
      Row(
        spacing: YfSpace.xs,
        children: [
          _Key(
            label: 'Your own keyboard, with emoji',
            icon: Ph.smiley,
            flex: 12,
            repeats: false,
            onTap: () {
              // Asking again brings back a keyboard that was swiped away.
              _focus.unfocus();
              WidgetsBinding.instance.addPostFrameCallback((_) => _focus.requestFocus());
            },
          ),
          _Key(
            label: 'Dictate',
            icon: Ph.microphone,
            flex: 12,
            repeats: false,
            onTap: () => unawaited(context.push('/dictate')),
          ),
          _Key(label: 'Space', flex: 40, onTap: () => _live.type(' ')),
          _Key(
            label: 'Enter',
            icon: Ph.keyReturn,
            accent: true,
            flex: 20,
            onTap: () => _live.key(Hid.enter),
          ),
        ],
      ),
    ];
  }

  List<Widget> _moreKeys(DeviceKind? kind) => [
    for (final from in const [0, 4, 8])
      _row([
        for (var i = from; i < from + 4; i++)
          KeyItem(id: 'f$i', label: 'F${i + 1}', hidCode: 0x3A + i),
      ]),
    _row(const [
      KeyItem(id: 'home', label: 'Home', hidCode: 0x4A),
      KeyItem(id: 'end', label: 'End', hidCode: 0x4D),
      KeyItem(id: 'pgup', label: 'Page up', hidCode: 0x4B),
      KeyItem(id: 'pgdn', label: 'Page down', hidCode: 0x4E),
    ]),
    _row(const [
      KeyItem(id: 'left', label: 'Left', icon: Ph.arrowLeft, hidCode: Hid.left),
      KeyItem(id: 'up', label: 'Up', icon: Ph.arrowUp, hidCode: Hid.up),
      KeyItem(id: 'down', label: 'Down', icon: Ph.arrowDown, hidCode: Hid.down),
      KeyItem(id: 'right', label: 'Right', icon: Ph.arrowRight, hidCode: Hid.right),
    ]),
    _row([
      const KeyItem(id: 'ins', label: 'Insert', hidCode: 0x49),
      const KeyItem(id: 'prt', label: 'Print', hidCode: 0x46),
      const KeyItem(id: 'caps', label: 'Caps lock', hidCode: 0x39),
      if (kind != DeviceKind.macos) const KeyItem(id: 'menu', label: 'Menu', hidCode: 0x65),
    ]),
  ];

  List<Widget> _numpad() {
    const rows = [
      [('Num', 0x53), ('/', 0x54), ('*', 0x55), ('-', 0x56)],
      [('7', 0x5F), ('8', 0x60), ('9', 0x61), ('+', 0x57)],
      [('4', 0x5C), ('5', 0x5D), ('6', 0x5E), ('=', 0x2E)],
      [('1', 0x59), ('2', 0x5A), ('3', 0x5B), ('⌫', Hid.backspace)],
      [('0', 0x62), ('.', 0x63), ('Tab', Hid.tab), ('Enter', 0x58)],
    ];
    return [
      for (final row in rows)
        Row(
          spacing: YfSpace.s,
          children: [
            for (final (name, code) in row)
              _Key(
                label: name == '⌫' ? 'Backspace' : name,
                icon: name == '⌫' ? Ph.backspace : null,
                accent: name == 'Enter',
                onTap: () => _live.key(code),
              ),
          ],
        ),
    ];
  }

  List<Widget> _media() => [
    for (final row in const [
      [
        ('Previous', Ph.skipBack, MediaKey.prev),
        ('Play or pause', Ph.playPause, MediaKey.play),
        ('Next', Ph.skipForward, MediaKey.next),
      ],
      [
        ('Mute', Ph.speakerSlash, MediaKey.mute),
        ('Quieter', Ph.speakerLow, MediaKey.down),
        ('Louder', Ph.speakerHigh, MediaKey.up),
      ],
    ])
      Row(
        spacing: YfSpace.s,
        children: [
          for (final (name, icon, key) in row)
            _Key(
              label: name,
              icon: icon,
              tall: true,
              accent: key == MediaKey.play,
              repeats: key == MediaKey.up || key == MediaKey.down,
              onTap: () => _core.input(MediaInput(key)),
            ),
        ],
      ),
  ];
}

/// One key. Held down it repeats after 400 ms, 25 times a second, or does something of its own.
class _Key extends StatefulWidget {
  const _Key({
    required this.label,
    required this.onTap,
    this.onHold,
    this.icon,
    this.active = false,
    this.accent = false,
    this.repeats = true,
    this.tall = false,
    this.flex = 10,
  });

  final String label;
  final VoidCallback onTap;
  final VoidCallback? onHold;
  final IconData? icon;
  final bool active;
  final bool accent;
  final bool repeats;
  final bool tall;
  final int flex;

  @override
  State<_Key> createState() => _KeyState();
}

class _KeyState extends State<_Key> {
  Timer? _timer;
  bool _held = false;

  void _down() {
    unawaited(HapticFeedback.selectionClick());
    _held = false;
    if (widget.repeats) widget.onTap();
    if (!widget.repeats && widget.onHold == null) return;
    _timer = Timer(const Duration(milliseconds: 400), () {
      _held = true;
      if (widget.onHold case final hold?) return hold();
      _timer = Timer.periodic(const Duration(milliseconds: 40), (_) => widget.onTap());
    });
  }

  void _up() {
    _timer?.cancel();
    if (!widget.repeats && !_held) widget.onTap();
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final on = widget.accent || widget.active;
    final fg = on ? p.onAccent : p.ink;
    return Expanded(
      flex: widget.flex,
      child: Semantics(
        button: true,
        label: widget.label,
        selected: widget.active ? true : null,
        onTap: widget.onTap,
        excludeSemantics: true,
        child: GestureDetector(
          onTapDown: (_) => _down(),
          onTapUp: (_) => _up(),
          onTapCancel: () => _timer?.cancel(),
          child: Container(
            height: widget.tall ? 72 : 46,
            decoration: BoxDecoration(
              color: on ? p.accent : p.raised,
              borderRadius: BorderRadius.circular(YfRadii.chip),
            ),
            alignment: Alignment.center,
            child: widget.icon != null
                ? Icon(widget.icon, size: widget.tall ? 24 : 18, color: fg)
                : FittedBox(
                    fit: BoxFit.scaleDown,
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 2),
                      child: Text(widget.label, style: YfType.strong.copyWith(color: fg)),
                    ),
                  ),
          ),
        ),
      ),
    );
  }
}

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/type_sync.dart';
import 'package:yfph/ui/key_row.dart';

/// Keys that phones do not have, by their USB numbers.
abstract final class Hid {
  static const enter = 0x28;
  static const escape = 0x29;
  static const backspace = 0x2A;
  static const tab = 0x2B;
  static const space = 0x2C;
  static const delete = 0x4C;
  static const right = 0x4F;
  static const left = 0x50;
  static const down = 0x51;
  static const up = 0x52;
  static const ctrl = 0xE0;
  static const shift = 0xE1;
  static const alt = 0xE2;
  static const win = 0xE3;

  /// The key of a letter or digit, or null.
  static int? of(String ch) {
    final c = ch.toLowerCase();
    if (c.length != 1) return null;
    final n = c.codeUnitAt(0);
    if (n >= 0x61 && n <= 0x7A) return 0x04 + n - 0x61;
    if (n >= 0x31 && n <= 0x39) return 0x1E + n - 0x31;
    return switch (c) {
      '0' => 0x27,
      ' ' => space,
      '-' => 0x2D,
      '=' => 0x2E,
      ',' => 0x36,
      '.' => 0x37,
      '/' => 0x38,
      _ => null,
    };
  }

  /// The key most shortcuts use: Command on a Mac, Control elsewhere.
  static int main(DeviceKind? kind) => kind == DeviceKind.macos ? win : ctrl;
}

extension Press on CoreApi {
  void press(int code) {
    input(KeyInput(code, down: true));
    input(KeyInput(code, down: false));
  }
}

/// A line to type in that writes at the cursor of the computer, with the keys a phone lacks.
///
/// It opens the phone's keyboard at once and sits right above it.
class TypeBar extends ConsumerStatefulWidget {
  const TypeBar({super.key, required this.onClose, this.kind});

  final VoidCallback onClose;
  final DeviceKind? kind;

  @override
  ConsumerState<TypeBar> createState() => _TypeBarState();
}

class _TypeBarState extends ConsumerState<TypeBar> {
  /// Stands before the text, so that deleting in an empty line is noticed too.
  static const _guard = '\u200B';

  final _sync = const TypeSync();
  final _focus = FocusNode();
  final _text = TextEditingController(text: _guard);
  String _sent = '';
  final Set<String> _mods = {};

  CoreApi get _core => ref.read(coreProvider);

  @override
  void initState() {
    super.initState();
    _text.selection = const TextSelection.collapsed(offset: 1);
    _focus.addListener(_onFocus);
  }

  /// The phone's own "hide keyboard" also closes the bar.
  void _onFocus() {
    if (!_focus.hasFocus && mounted) widget.onClose();
  }

  @override
  void dispose() {
    _focus
      ..removeListener(_onFocus)
      ..dispose();
    _text.dispose();
    super.dispose();
  }

  void _show(String text) => _text.value = TextEditingValue(
    text: '$_guard$text',
    selection: TextSelection.collapsed(offset: text.length + 1),
  );

  void _onChanged(String raw) {
    if (!raw.startsWith(_guard)) {
      if (_sent.isEmpty) {
        _core.press(Hid.backspace);
        _show('');
        return;
      }
    }
    final now = raw.replaceAll(_guard, '');
    final d = _sync.change(_sent, now);
    if (d == null) return _show(_sent);
    if (_mods.isNotEmpty && d.back == 0) {
      final key = Hid.of(d.text);
      if (key != null) {
        _core.input(ComboInput([..._codes, key]));
        setState(_mods.clear);
        return _show(_sent);
      }
    }
    _core.input(TextInput(d.text, back: d.back));
    _sent = now;
    if (!raw.startsWith(_guard)) _show(now);
  }

  List<int> get _codes => [
    if (_mods.contains('ctrl')) Hid.ctrl,
    if (_mods.contains('alt')) Hid.alt,
    if (_mods.contains('win')) Hid.win,
  ];

  void _key(int code) {
    if (_mods.isEmpty) {
      _core.press(code);
    } else {
      _core.input(ComboInput([..._codes, code]));
      setState(_mods.clear);
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final mac = widget.kind == DeviceKind.macos;
    return Material(
      color: p.bg,
      child: Padding(
        padding: const EdgeInsets.all(YfSpace.s),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: YfSpace.s,
          children: [
            Row(
              spacing: YfSpace.s,
              children: [
                Expanded(
                  child: TextField(
                    controller: _text,
                    focusNode: _focus,
                    autofocus: true,
                    autocorrect: false,
                    enableSuggestions: false,
                    textInputAction: TextInputAction.newline,
                    keyboardType: TextInputType.text,
                    onChanged: _onChanged,
                    onEditingComplete: () {
                      _key(Hid.enter);
                      _sent = '';
                      _show('');
                    },
                    decoration: InputDecoration(
                      labelText: 'Types on the computer',
                      floatingLabelBehavior: FloatingLabelBehavior.never,
                      fillColor: p.surface,
                    ),
                  ),
                ),
                YfIconButton(icon: Ph.x, label: 'Close the keyboard', onTap: widget.onClose),
              ],
            ),
            KeyRow(
              active: _mods,
              keys: [
                const KeyItem(id: 'esc', label: 'Esc', hidCode: Hid.escape),
                const KeyItem(id: 'tab', label: 'Tab', hidCode: Hid.tab),
                KeyItem(id: 'ctrl', label: mac ? 'Control' : 'Ctrl'),
                KeyItem(id: 'alt', label: mac ? 'Option' : 'Alt'),
                KeyItem(id: 'win', label: mac ? 'Command' : 'Win'),
                const KeyItem(id: 'left', label: 'Left', icon: Ph.arrowLeft, hidCode: Hid.left),
                const KeyItem(id: 'up', label: 'Up', icon: Ph.arrowUp, hidCode: Hid.up),
                const KeyItem(id: 'down', label: 'Down', icon: Ph.arrowDown, hidCode: Hid.down),
                const KeyItem(id: 'right', label: 'Right', icon: Ph.arrowRight, hidCode: Hid.right),
              ],
              onTap: (k) {
                final code = k.hidCode;
                if (code != null) return _key(code);
                setState(() => _mods.contains(k.id) ? _mods.remove(k.id) : _mods.add(k.id));
              },
            ),
          ],
        ),
      ),
    );
  }
}

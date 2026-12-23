import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/type_bar.dart';

/// Keys pressed together, with a name.
typedef NamedKeys = ({String label, List<int> codes});

/// How keys are written, like `Ctrl + Shift + Z`.
String keysText(List<int> codes, {DeviceKind? kind}) {
  final mac = kind == DeviceKind.macos;
  String one(int c) => switch (c) {
    Hid.ctrl => mac ? 'Control' : 'Ctrl',
    Hid.shift => 'Shift',
    Hid.alt => mac ? 'Option' : 'Alt',
    Hid.win => mac ? 'Command' : 'Win',
    >= 0x04 && <= 0x1D => String.fromCharCode(0x41 + c - 4),
    0x27 => '0',
    >= 0x1E && <= 0x26 => String.fromCharCode(0x31 + c - 0x1E),
    >= 0x3A && <= 0x45 => 'F${c - 0x39}',
    _ => _named.where((n) => n.$2 == c).firstOrNull?.$1 ?? '?',
  };
  return codes.map(one).join(' + ');
}

const _named = [
  ('Space', Hid.space),
  ('Enter', Hid.enter),
  ('Esc', Hid.escape),
  ('Tab', Hid.tab),
  ('Delete', Hid.delete),
  ('Backspace', Hid.backspace),
  ('Left', Hid.left),
  ('Right', Hid.right),
  ('Up', Hid.up),
  ('Down', Hid.down),
  ('[', 0x2F),
  (']', 0x30),
  ('-', 0x2D),
  ('=', 0x2E),
  (',', 0x36),
  ('.', 0x37),
  ('/', 0x38),
];

/// Keys as they are kept, `224,226,30`, and back.
List<int> codesOf(String s) => [for (final c in s.split(',')) ?int.tryParse(c)];

/// Asks for keys and a name for them. Null when it was closed. An empty list of codes means that
/// the person wants the button gone.
Future<NamedKeys?> askKeys(
  BuildContext context, {
  required String title,
  String label = '',
  List<int> codes = const [],
  DeviceKind? kind,
  bool canRemove = false,
  bool named = true,
}) => showYfSheet<NamedKeys>(
  context,
  builder: (_) => _AskKeys(
    title: title,
    label: label,
    codes: codes,
    kind: kind,
    canRemove: canRemove,
    named: named,
  ),
);

class _AskKeys extends StatefulWidget {
  const _AskKeys({
    required this.title,
    required this.label,
    required this.codes,
    required this.kind,
    required this.canRemove,
    required this.named,
  });

  final String title;
  final String label;
  final List<int> codes;
  final DeviceKind? kind;
  final bool canRemove;
  final bool named;

  @override
  State<_AskKeys> createState() => _AskKeysState();
}

class _AskKeysState extends State<_AskKeys> {
  late final _label = TextEditingController(text: widget.label);
  late final Set<int> _mods = {...widget.codes.where((c) => c >= Hid.ctrl)};
  late int? _key = widget.codes.where((c) => c < Hid.ctrl).firstOrNull;
  late final _letter = TextEditingController(
    text: _key != null && _key! <= 0x27 ? keysText([_key!]) : '',
  );

  @override
  void dispose() {
    _label.dispose();
    _letter.dispose();
    super.dispose();
  }

  List<int> get _codes => [
    for (final m in const [Hid.win, Hid.ctrl, Hid.alt, Hid.shift])
      if (_mods.contains(m)) m,
    ?_key,
  ];

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final codes = _codes;
    String word(int c) => keysText([c], kind: widget.kind);
    return SingleChildScrollView(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text(widget.title, style: YfType.heading.copyWith(color: p.ink)),
          if (widget.named)
            TextField(
              controller: _label,
              maxLength: 14,
              textCapitalization: TextCapitalization.sentences,
              decoration: const InputDecoration(hintText: 'Name, like Brush', counterText: ''),
              onChanged: (_) => setState(() {}),
              onTapOutside: (_) => FocusScope.of(context).unfocus(),
            ),
          Wrap(
            spacing: YfSpace.s,
            runSpacing: YfSpace.s,
            children: [
              for (final m in const [Hid.ctrl, Hid.alt, Hid.shift, Hid.win])
                YfPress(
                  radius: YfRadii.chip,
                  selected: _mods.contains(m),
                  color: _mods.contains(m) ? p.accent : p.raised,
                  onTap: () => setState(() => _mods.contains(m) ? _mods.remove(m) : _mods.add(m)),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: YfSpace.l, vertical: YfSpace.m),
                    child: Text(
                      word(m),
                      style: YfType.strong.copyWith(color: _mods.contains(m) ? p.onAccent : p.ink),
                    ),
                  ),
                ),
            ],
          ),
          TextField(
            controller: _letter,
            maxLength: 1,
            autocorrect: false,
            inputFormatters: [FilteringTextInputFormatter.allow(RegExp('[a-zA-Z0-9]'))],
            decoration: const InputDecoration(hintText: 'A letter or number', counterText: ''),
            onChanged: (v) => setState(() => _key = Hid.of(v)),
            onTapOutside: (_) => FocusScope.of(context).unfocus(),
          ),
          YfChips<int>(
            scroll: true,
            inCard: true,
            value: _key,
            choices: [
              for (final (name, code) in _named) YfChoice(code, name),
              for (var i = 0; i < 12; i++) YfChoice(0x3A + i, 'F${i + 1}'),
            ],
            onChanged: (c) => setState(() {
              _key = c;
              _letter.clear();
            }),
          ),
          YfPrimaryButton(
            label: 'Save',
            trailing: codes.isEmpty ? null : keysText(codes, kind: widget.kind),
            onTap: codes.isEmpty
                ? null
                : () => Navigator.of(context).pop((
                    label: _label.text.trim().isEmpty
                        ? keysText(codes, kind: widget.kind)
                        : _label.text.trim(),
                    codes: codes,
                  )),
          ),
          if (widget.canRemove)
            YfQuietButton(
              label: 'Remove this key',
              danger: true,
              onTap: () => Navigator.of(context).pop((label: '', codes: const <int>[])),
            ),
        ],
      ),
    );
  }
}

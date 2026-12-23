import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/hid.dart';
import 'package:yfph/ui/key_row.dart';
import 'package:yfph/ui/live_typing.dart';

export 'package:yfph/ui/hid.dart';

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
  final _focus = FocusNode();
  late final _live = LiveTyping(ref.read(coreProvider));

  @override
  void initState() {
    super.initState();
    _live;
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
    _live.dispose();
    super.dispose();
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
                  child: LiveField(
                    live: _live,
                    focusNode: _focus,
                    autofocus: true,
                    hint: 'Types on the computer',
                    decoration: InputDecoration(fillColor: p.surface),
                  ),
                ),
                YfIconButton(icon: Ph.x, label: 'Close the keyboard', onTap: widget.onClose),
              ],
            ),
            ListenableBuilder(
              listenable: _live,
              builder: (context, _) => KeyRow(
                active: {for (final m in _live.mods) '$m'},
                locked: {for (final m in _live.locked) '$m'},
                keys: [
                  const KeyItem(id: 'esc', label: 'Esc', hidCode: Hid.escape),
                  const KeyItem(id: 'tab', label: 'Tab', hidCode: Hid.tab),
                  KeyItem(id: '${Hid.ctrl}', label: mac ? 'Control' : 'Ctrl'),
                  KeyItem(id: '${Hid.alt}', label: mac ? 'Option' : 'Alt'),
                  KeyItem(id: '${Hid.win}', label: mac ? 'Command' : 'Win'),
                  const KeyItem(id: 'left', label: 'Left', icon: Ph.arrowLeft, hidCode: Hid.left),
                  const KeyItem(id: 'up', label: 'Up', icon: Ph.arrowUp, hidCode: Hid.up),
                  const KeyItem(id: 'down', label: 'Down', icon: Ph.arrowDown, hidCode: Hid.down),
                  const KeyItem(
                    id: 'right',
                    label: 'Right',
                    icon: Ph.arrowRight,
                    hidCode: Hid.right,
                  ),
                ],
                onTap: (k) =>
                    k.hidCode == null ? _live.tapMod(int.parse(k.id)) : _live.key(k.hidCode!),
                onLongPress: (k) =>
                    k.hidCode == null ? _live.lockMod(int.parse(k.id)) : _live.key(k.hidCode!),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

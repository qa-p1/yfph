import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/ask_keys.dart';
import 'package:yfph/ui/parts.dart';

/// Keys that work in every program. A click on them waits for new ones.
class HotkeyCard extends ConsumerStatefulWidget {
  const HotkeyCard({super.key});

  @override
  ConsumerState<HotkeyCard> createState() => _HotkeyCardState();
}

class _HotkeyCardState extends ConsumerState<HotkeyCard> {
  /// The hotkey that waits for keys.
  String? _waits;
  String? _why;
  final _focus = FocusNode();

  static const _icons = {
    'mute': Ph.microphoneSlash,
    'camera': Ph.videoCamera,
    'next_camera': Ph.squaresFour,
    'ring': Ph.bell,
    'stop_all': Ph.stop,
  };

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  void _wait(String id) {
    setState(() {
      _waits = _waits == id ? null : id;
      _why = null;
    });
    _focus.requestFocus();
  }

  static int? _code(KeyEvent e) {
    final usage = e.physicalKey.usbHidUsage;
    return usage >> 16 == 7 ? usage & 0xFFFF : null;
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    final id = _waits;
    if (id == null) return KeyEventResult.ignored;
    if (e is! KeyDownEvent) return KeyEventResult.handled;
    final code = _code(e);
    if (code == null || (code >= 224 && code <= 231)) return KeyEventResult.handled;
    final kb = HardwareKeyboard.instance;
    final mods = [
      if (kb.isControlPressed) Hid.ctrl,
      if (kb.isAltPressed) Hid.alt,
      if (kb.isShiftPressed) Hid.shift,
      if (kb.isMetaPressed) Hid.win,
    ];
    if (code == Hid.escape && mods.isEmpty) {
      setState(() => _waits = null);
    } else if ((code == Hid.backspace || code == Hid.delete) && mods.isEmpty) {
      _set(id, const []);
    } else {
      _set(id, [...mods, code]);
    }
    return KeyEventResult.handled;
  }

  Future<void> _set(String id, List<int> keys) async {
    setState(() => _waits = null);
    try {
      await ref.read(coreProvider).ask('hotkeys.set', {'id': id, 'keys': keys});
    } on AppFailure catch (f) {
      if (mounted) setState(() => _why = '${keysText(keys, kind: ref.live.me.kind)}: ${f.message}');
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final kind = ref.live.me.kind;
    final all = ref.watch(topicProvider('hotkeys'))?.maps('keys') ?? const [];
    final broken = all.map((k) => k.str('why')).where((w) => w.isNotEmpty).toSet();
    return Focus(
      focusNode: _focus,
      onKeyEvent: _key,
      onFocusChange: (has) {
        if (!has && _waits != null) setState(() => _waits = null);
      },
      child: YfCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.s,
          children: [
            Text('Hotkeys', style: YfType.title.copyWith(color: p.ink)),
            if (all.isEmpty)
              const SizedBox(height: 120, child: Center(child: CircularProgressIndicator())),
            for (final k in all)
              Row(
                children: [
                  Expanded(
                    child: YfRow(icon: _icons[k.str('id')] ?? Ph.keyboard, title: k.str('name')),
                  ),
                  _Keys(
                    text: _waits == k.str('id')
                        ? 'Press keys'
                        : k.codes.isEmpty
                        ? 'None'
                        : keysText(k.codes, kind: kind).replaceAll(' + ', ' '),
                    label: 'Change the keys for ${k.str('name')}',
                    waits: _waits == k.str('id'),
                    broken: k.str('why').isNotEmpty,
                    onTap: () => _wait(k.str('id')),
                  ),
                ],
              ),
            if (_waits != null)
              Text(
                'Press the new keys together. Backspace: no keys. Esc: as it was.',
                style: YfType.caption.copyWith(color: p.inkSoft),
              )
            else if (_why != null)
              Text(_why!, style: YfType.caption.copyWith(color: p.warn))
            else
              for (final w in broken) Text(w, style: YfType.caption.copyWith(color: p.warn)),
          ],
        ),
      ),
    );
  }
}

extension on Map<String, Object?> {
  List<int> get codes => [
    for (final c in this['keys'] as List<Object?>? ?? const <Object?>[])
      if (c is num) c.toInt(),
  ];
}

class _Keys extends StatelessWidget {
  const _Keys({
    required this.text,
    required this.label,
    required this.waits,
    required this.broken,
    required this.onTap,
  });

  final String text;
  final String label;
  final bool waits;
  final bool broken;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPress(
      onTap: onTap,
      radius: YfRadii.chip,
      color: waits
          ? p.accent
          : broken
          ? p.warnSoft
          : p.raised,
      label: '$label, $text',
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: YfSpace.m, vertical: YfSpace.s),
        child: Text(
          text,
          style: YfType.caption.copyWith(
            color: waits
                ? p.onAccent
                : broken
                ? p.warn
                : p.ink,
            fontWeight: FontWeight.w600,
          ),
        ),
      ),
    );
  }
}

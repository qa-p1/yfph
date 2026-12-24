import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/type_sync.dart';
import 'package:yfph/ui/hid.dart';

/// A text field whose changes are typed at the cursor of the other device, together with the keys
/// that a phone lacks. A modifier counts for the next key, or stays when it is locked.
class LiveTyping extends ChangeNotifier {
  LiveTyping(this.core) {
    _show('');
  }

  final CoreApi core;
  final text = TextEditingController();

  /// Stands before the text, so that deleting in an empty line is noticed too.
  static const _guard = '\u200B';
  static const _sync = TypeSync();
  String _sent = '';
  final _mods = <int>{};
  final _locked = <int>{};

  Set<int> get mods => {..._mods, ..._locked};
  Set<int> get locked => _locked;

  bool get _shiftOnly => mods.length == 1 && mods.contains(Hid.shift);

  /// Nothing is in the line.
  final ValueNotifier<bool> isEmpty = ValueNotifier(true);

  void _show(String s) {
    text.value = TextEditingValue(
      text: '$_guard$s',
      selection: TextSelection.collapsed(offset: s.length + 1),
    );
    isEmpty.value = s.isEmpty;
  }

  void _used() {
    if (_mods.isEmpty) return;
    _mods.clear();
    notifyListeners();
  }

  /// For [TextField.onChanged].
  void onChanged(String raw) {
    final deleted = !raw.startsWith(_guard);
    if (deleted && _sent.isEmpty) {
      core.press(Hid.backspace);
      return _show('');
    }
    final now = raw.replaceAll(_guard, '');
    final d = _sync.change(_sent, now);
    if (d == null) return _show(_sent);
    if (mods.isNotEmpty && d.back == 0 && !_shiftOnly) {
      final code = Hid.of(d.text);
      if (code != null) {
        core.input(ComboInput([...mods, code]));
        _used();
        return _show(_sent);
      }
    }
    core.input(TextInput(d.text, back: d.back));
    _sent = now;
    isEmpty.value = now.isEmpty;
    if (deleted) _show(now);
  }

  /// A letter of the keys on the page.
  void type(String ch) {
    final code = Hid.of(ch);
    if (mods.isNotEmpty && !_shiftOnly && code != null) {
      core.input(ComboInput([...mods, code]));
      return _used();
    }
    final out = _shiftOnly ? ch.toUpperCase() : ch;
    core.input(TextInput(out));
    _sent += out;
    _show(_sent);
    _used();
  }

  void backspace() {
    if (_sent.isEmpty) return core.press(Hid.backspace);
    final left = TypeSync.splitGraphemes(_sent)..removeLast();
    core.input(const TextInput('', back: 1));
    _sent = left.join();
    _show(_sent);
  }

  /// Any other key. The cursor may be elsewhere afterwards, so the line starts anew.
  void key(int code) {
    mods.isEmpty ? core.press(code) : core.input(ComboInput([...mods, code]));
    _used();
    _sent = '';
    _show('');
  }

  void tapMod(int code) {
    if (!_locked.remove(code) && !_mods.remove(code)) _mods.add(code);
    notifyListeners();
  }

  void lockMod(int code) {
    _mods.remove(code);
    if (!_locked.remove(code)) _locked.add(code);
    notifyListeners();
  }

  @override
  void dispose() {
    text.dispose();
    isEmpty.dispose();
    super.dispose();
  }
}

/// The field for [LiveTyping], with a hint while nothing is in it.
class LiveField extends StatelessWidget {
  const LiveField({
    super.key,
    required this.live,
    required this.hint,
    this.focusNode,
    this.autofocus = false,
    this.style,
    this.decoration = const InputDecoration(),
  });

  final LiveTyping live;
  final String hint;
  final FocusNode? focusNode;
  final bool autofocus;
  final TextStyle? style;
  final InputDecoration decoration;

  @override
  Widget build(BuildContext context) => Stack(
    alignment: Alignment.centerLeft,
    children: [
      Semantics(
        label: hint,
        child: TextField(
          key: const ValueKey('live_field'),
          controller: live.text,
          focusNode: focusNode,
          autofocus: autofocus,
          autocorrect: false,
          enableSuggestions: false,
          style: style,
          textInputAction: TextInputAction.newline,
          keyboardType: TextInputType.text,
          onChanged: live.onChanged,
          onEditingComplete: () => live.key(Hid.enter),
          decoration: decoration,
        ),
      ),
      IgnorePointer(
        child: ExcludeSemantics(
          child: Padding(
            padding: decoration.contentPadding ?? const EdgeInsets.symmetric(horizontal: YfSpace.l),
            child: ValueListenableBuilder(
              valueListenable: live.isEmpty,
              builder: (context, empty, _) => Text(
                empty ? hint : '',
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: (style ?? YfType.body).copyWith(color: context.yf.inkFaint),
              ),
            ),
          ),
        ),
      ),
    ],
  );
}

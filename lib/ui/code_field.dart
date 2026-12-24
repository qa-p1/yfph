import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Six digits in six boxes. One field takes the typing, so pasting and deleting work as anywhere.
class CodeField extends StatefulWidget {
  const CodeField({super.key, required this.onFull, this.enabled = true, this.length = 6});

  final ValueChanged<String> onFull;
  final bool enabled;
  final int length;

  @override
  State<CodeField> createState() => CodeFieldState();
}

class CodeFieldState extends State<CodeField> {
  final _text = TextEditingController();
  final _focus = FocusNode();

  @override
  void initState() {
    super.initState();
    _focus.addListener(() => setState(() {}));
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  void clear() {
    setState(_text.clear);
    _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final now = _text.text;
    return Stack(
      children: [
        ExcludeSemantics(
          child: Row(
            spacing: YfSpace.s,
            children: [
              for (var i = 0; i < widget.length; i++)
                Expanded(
                  child: AnimatedContainer(
                    duration: YfMotion.quick,
                    height: YfSize.primary,
                    alignment: Alignment.center,
                    decoration: BoxDecoration(
                      color: p.raised,
                      borderRadius: BorderRadius.circular(YfRadii.chip),
                      border: Border.all(
                        width: 2,
                        color: _focus.hasFocus && i == now.length ? p.accent : p.raised,
                      ),
                    ),
                    child: FittedBox(
                      child: Text(
                        i < now.length ? now[i] : '',
                        style: YfType.heading.copyWith(color: p.ink),
                      ),
                    ),
                  ),
                ),
            ],
          ),
        ),
        // On top and see-through: it has the keyboard, the paste menu and the screen reader.
        Positioned.fill(
          child: Opacity(
            opacity: 0,
            alwaysIncludeSemantics: true,
            child: TextField(
              key: const ValueKey('pair_code'),
              controller: _text,
              focusNode: _focus,
              enabled: widget.enabled,
              autofocus: true,
              keyboardType: TextInputType.number,
              autofillHints: const [AutofillHints.oneTimeCode],
              textInputAction: TextInputAction.done,
              expands: true,
              maxLines: null,
              showCursor: false,
              inputFormatters: [
                FilteringTextInputFormatter.digitsOnly,
                LengthLimitingTextInputFormatter(widget.length),
              ],
              decoration: InputDecoration(labelText: '${widget.length} digits'),
              onTapOutside: (_) => _focus.unfocus(),
              onChanged: (v) {
                setState(() {});
                if (v.length == widget.length) {
                  _focus.unfocus();
                  widget.onFull(v);
                }
              },
            ),
          ),
        ),
      ],
    );
  }
}

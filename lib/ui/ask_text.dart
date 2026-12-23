import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Asks for a short text. Null when it was closed.
Future<String?> askText(
  BuildContext context, {
  required String title,
  required String yes,
  String start = '',
  String hint = '',
  int max = 24,
  int lines = 1,
  TextInputType? keyboard,
}) => showYfSheet<String>(
  context,
  builder: (_) => _AskText(
    title: title,
    yes: yes,
    start: start,
    hint: hint,
    max: max,
    lines: lines,
    keyboard: keyboard,
  ),
);

class _AskText extends StatefulWidget {
  const _AskText({
    required this.title,
    required this.yes,
    required this.start,
    required this.hint,
    required this.max,
    required this.lines,
    required this.keyboard,
  });

  final String title;
  final String yes;
  final String start;
  final String hint;
  final int max;
  final int lines;
  final TextInputType? keyboard;

  @override
  State<_AskText> createState() => _AskTextState();
}

class _AskTextState extends State<_AskText> {
  late final _text = TextEditingController(text: widget.start)
    ..selection = TextSelection(baseOffset: 0, extentOffset: widget.start.length);

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  void _done() {
    final t = _text.text.trim();
    if (t.isNotEmpty) Navigator.of(context).pop(t);
  }

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: YfSpace.l,
    children: [
      Text(widget.title, style: YfType.heading.copyWith(color: context.yf.ink)),
      TextField(
        controller: _text,
        autofocus: true,
        maxLength: widget.max,
        maxLines: widget.lines,
        keyboardType: widget.keyboard,
        textCapitalization: TextCapitalization.sentences,
        decoration: InputDecoration(hintText: widget.hint, counterText: ''),
        onSubmitted: widget.lines == 1 ? (_) => _done() : null,
        onTapOutside: (_) => FocusScope.of(context).unfocus(),
      ),
      ValueListenableBuilder(
        valueListenable: _text,
        builder: (context, v, _) =>
            YfPrimaryButton(label: widget.yes, onTap: v.text.trim().isEmpty ? null : _done),
      ),
    ],
  );
}

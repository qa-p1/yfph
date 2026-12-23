import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/ui/qr_card.dart';
import 'package:yfph/ui/topic.dart';

/// How many look at the shared screen, in words.
String classWatching(Map<String, Object?> lesson) => switch (lesson.num0('viewers').round()) {
  0 => 'Nobody is watching yet',
  1 => '1 is watching',
  final n => '$n are watching',
};

/// How a class gets in: a code to scan and the address to type.
class ClassCode extends StatelessWidget {
  const ClassCode({super.key, required this.lesson});

  /// What the computer tells about `class`.
  final Map<String, Object?> lesson;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final url = lesson.str('url');
    if (url.isEmpty) {
      return Text(
        'The computer is not in a network, so nobody can get in.',
        style: YfType.body.copyWith(color: p.warn),
      );
    }
    return Column(
      spacing: YfSpace.m,
      children: [
        Center(child: LinkCode(url, label: 'Code for the class', size: 180)),
        SelectableText(
          url,
          textAlign: TextAlign.center,
          style: YfType.strong.copyWith(color: p.ink),
        ),
        Text(
          'Scan it in the same Wi-Fi. Up to ${lesson.num0('most', 30).round()} browsers can look, and '
          'nobody can touch anything.',
          textAlign: TextAlign.center,
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
      ],
    );
  }
}

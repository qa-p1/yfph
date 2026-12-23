import 'dart:async';
import 'dart:convert';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/ui/icon_names.dart';
import 'package:yfph/ui/parts.dart';

/// Words that people type and that no icon has in its name.
const _also = {
  'mic': 'microphone',
  'mute': 'microphoneSlash speakerSlash',
  'webcam': 'videoCamera camera',
  'live': 'broadcast record',
  'stream': 'broadcast',
  'game': 'gameController',
  'volume': 'speaker',
  'web': 'globe browser',
  'internet': 'globe browser',
  'settings': 'gear',
  'home': 'house',
  'mail': 'envelope',
  'delete': 'trash',
  'light': 'lightbulb sun',
  'launch': 'rocket',
  'photo': 'image camera',
  'screenshot': 'crop',
  'break': 'coffee',
  'sound': 'speaker music wave',
  'song': 'music',
  'love': 'heart',
  'fire': 'flame',
  'win': 'trophy',
  'work': 'briefcase',
};

/// The icons for what was typed, the best first.
@visibleForTesting
List<String> searchIcons(String typed) {
  final words = typed.toLowerCase().split(RegExp(r'\s+')).where((w) => w.isNotEmpty).toList();
  if (words.isEmpty) return allIcons.keys.toList();
  bool has(String name, String w) =>
      name.contains(w) ||
      (_also[w]?.split(' ').any((a) => name.startsWith(a.toLowerCase())) ?? false);
  final hits = [
    for (final n in allIcons.keys)
      if (words.every((w) => has(n.toLowerCase(), w))) n,
  ];
  int rank(String n) => n.toLowerCase() == words.join()
      ? 0
      : n.toLowerCase().startsWith(words.first)
      ? 1
      : 2;
  final at = {for (final (i, n) in hits.indexed) n: rank(n) * 10000 + i};
  return hits..sort((a, b) => at[a]!.compareTo(at[b]!));
}

/// `rocketLaunch` for people: `rocket launch`.
String iconWords(String name) =>
    name.replaceAllMapped(RegExp('[A-Z]'), (m) => ' ${m[0]!.toLowerCase()}');

/// Asks for an icon by its name.
Future<String?> pickIcon(BuildContext context) =>
    showYfSheet<String>(context, builder: (_) => const _IconPicker());

class _IconPicker extends StatefulWidget {
  const _IconPicker();

  @override
  State<_IconPicker> createState() => _IconPickerState();
}

class _IconPickerState extends State<_IconPicker> {
  List<String> _found = allIcons.keys.toList();

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return SizedBox(
      height: 460,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Pick an icon', style: YfType.heading.copyWith(color: p.ink)),
          TextField(
            decoration: InputDecoration(
              prefixIcon: const Icon(Ph.magnifyingGlass),
              hintText: 'Search ${allIcons.length} icons',
            ),
            onChanged: (v) => setState(() => _found = searchIcons(v)),
            onTapOutside: (_) => FocusScope.of(context).unfocus(),
          ),
          Expanded(
            child: _found.isEmpty
                ? Center(
                    child: Text(
                      'No icon has that name',
                      style: YfType.body.copyWith(color: p.inkSoft),
                    ),
                  )
                : GridView.builder(
                    gridDelegate: const SliverGridDelegateWithMaxCrossAxisExtent(
                      maxCrossAxisExtent: 64,
                      mainAxisSpacing: YfSpace.s,
                      crossAxisSpacing: YfSpace.s,
                    ),
                    itemCount: _found.length,
                    itemBuilder: (context, i) => YfPress(
                      onTap: () => Navigator.of(context).pop(_found[i]),
                      radius: YfRadii.chip,
                      color: p.raised,
                      label: iconWords(_found[i]),
                      child: Center(child: Icon(allIcons[_found[i]], size: 24, color: p.ink)),
                    ),
                  ),
          ),
        ],
      ),
    );
  }
}

/// A photo of the person as a small square picture, ready to be kept in a deck. Null when none was
/// chosen or it could not be read.
Future<String?> pickSquare(BuildContext context) async {
  final f = await pickFile(photo: true);
  if (f == null) return null;
  try {
    return base64Encode(await squarePicture(f.bytes));
  } catch (_) {
    if (context.mounted) say(context, 'That picture could not be read.');
    return null;
  }
}

/// The middle of a picture as a PNG of 144 by 144 points.
@visibleForTesting
Future<Uint8List> squarePicture(Uint8List bytes) async {
  const side = 144.0;
  final codec = await ui.instantiateImageCodec(bytes);
  final image = (await codec.getNextFrame()).image;
  final (w, h) = (image.width.toDouble(), image.height.toDouble());
  final cut = w < h ? w : h;
  final rec = ui.PictureRecorder();
  Canvas(rec).drawImageRect(
    image,
    Rect.fromCenter(center: Offset(w / 2, h / 2), width: cut, height: cut),
    const Rect.fromLTWH(0, 0, side, side),
    Paint()..filterQuality = FilterQuality.medium,
  );
  final small = await rec.endRecording().toImage(side.toInt(), side.toInt());
  final png = await small.toByteData(format: ui.ImageByteFormat.png);
  image.dispose();
  small.dispose();
  return png!.buffer.asUint8List();
}

import 'dart:async';

import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/icon_picker.dart';
import 'package:yfph/ui/parts.dart';

/// Colour, icon or picture, and name of one face of a button.
class FaceCard extends StatelessWidget {
  const FaceCard({super.key, required this.face, required this.onChanged, this.title = 'Look'});

  final DeckFace face;
  final ValueChanged<DeckFace> onChanged;
  final String title;

  DeckFace _with({String? label, String? icon, String? picture, String? color}) => DeckFace(
    label: label ?? face.label,
    icon: icon ?? face.icon,
    picture: picture ?? (icon == null ? face.picture : null),
    color: color ?? face.color,
  );

  Future<void> _icon(BuildContext context) async {
    final got = await pickIcon(context);
    if (got != null) onChanged(_with(icon: got));
  }

  Future<void> _picture(BuildContext context) async {
    final got = await pickSquare(context);
    if (got != null) onChanged(_with(picture: got));
  }

  Future<void> _label(BuildContext context) async {
    final got = await askText(
      context,
      title: 'Name of the button',
      yes: 'Done',
      start: face.label,
      max: 24,
    );
    if (got != null) onChanged(_with(label: got));
  }

  @override
  Widget build(BuildContext context) => YfCard(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text(title, style: YfType.strong.copyWith(color: context.yf.ink)),
        SwatchPicker(
          value: face.color,
          onChanged: (c) => onChanged(_with(color: c)),
        ),
        YfRow(
          icon: face.picture == null ? iconByName(face.icon) : Ph.image,
          title: face.picture == null ? 'Icon' : 'Your picture',
          detail: face.picture == null ? iconWords(face.icon) : 'Instead of an icon',
          trailing: InlineButton(label: 'Change', onTap: () => unawaited(_icon(context))),
        ),
        YfRow(
          icon: Ph.textAa,
          title: 'Name',
          detail: face.label,
          trailing: InlineButton(label: 'Change', onTap: () => unawaited(_label(context))),
        ),
        YfQuietButton(
          label: 'Use a picture of yours',
          icon: Ph.image,
          onTap: () => unawaited(_picture(context)),
        ),
      ],
    ),
  );
}

extension Faces on DeckButton {
  DeckFace get face => DeckFace(label: label, icon: icon, picture: picture, color: color);

  DeckButton withFace(DeckFace f) => copyWith(
    label: f.label,
    icon: f.icon,
    picture: f.picture,
    clearPicture: f.picture == null,
    color: f.color,
  );

  /// Whether any step runs a script.
  bool get hasScript => [...tap, ...hold].any((s) => s.kind == 'script');
}

/// The steps that say by themselves whether a button is on, so that it can have a second face.
bool knowsItsState(DeckButton b) => b.tap.any(
  (s) => switch (s.kind) {
    'obs' => s.args['do'] != 'mute',
    'yfph' => s.args['do'] == 'mute' || s.args['do'] == 'camera',
    'media' => s.args['k'] == 'mute',
    _ => false,
  },
);

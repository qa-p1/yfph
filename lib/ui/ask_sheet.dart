import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Confirmation bottom sheet / dialog built on [showYfSheet].
Future<bool> ask(
  BuildContext context, {
  required String title,
  required String detail,
  required String yes,
  String cancel = 'Cancel',
  bool danger = false,
}) async {
  final result = await showYfSheet<bool>(
    context,
    builder: (ctx) => Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.l,
      children: [
        Text(title, style: YfType.heading.copyWith(color: ctx.yf.ink)),
        Text(detail, style: YfType.body.copyWith(color: ctx.yf.inkSoft)),
        if (danger)
          YfQuietButton(label: yes, danger: true, onTap: () => Navigator.of(ctx).pop(true))
        else
          YfPrimaryButton(label: yes, onTap: () => Navigator.of(ctx).pop(true)),
        YfQuietButton(label: cancel, onTap: () => Navigator.of(ctx).pop(false)),
      ],
    ),
  );
  return result ?? false;
}

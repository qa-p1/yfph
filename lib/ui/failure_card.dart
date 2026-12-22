import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';

/// Displays an [AppFailure] in plain language with an optional fix button.
class FailureCard extends StatelessWidget {
  const FailureCard({super.key, required this.failure, this.onFix});

  final AppFailure failure;
  final VoidCallback? onFix;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      liveRegion: true,
      child: YfCard(
        color: p.warnSoft,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.m,
              children: [
                Icon(Ph.warningCircle, size: 22, color: p.warn),
                Expanded(
                  child: Text(failure.message, style: YfType.strong.copyWith(color: p.warn)),
                ),
              ],
            ),
            if (failure.fix != null && onFix != null)
              YfQuietButton(label: failure.fix!, onTap: onFix, onPage: true),
          ],
        ),
      ),
    );
  }
}

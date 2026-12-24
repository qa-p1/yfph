import 'package:flutter/widgets.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// Opens a page on a phone. Says so when the app is not open there.
Future<bool> openOnPhone(BuildContext context, CoreApi core, Device phone, String page) async {
  final ok = await tryIt(context, () async {
    final Map<String, Object?> v;
    try {
      v = await core.ask('page.open', {'page': page}, phone.id, const Duration(seconds: 4));
    } on AppFailure {
      throw AppFailure(FailureCode.refused, 'Open yfph on ${phone.name} first.');
    }
    if (v['shown'] != true) {
      throw AppFailure(FailureCode.refused, 'Open yfph on ${phone.name} first.');
    }
  });
  return ok;
}

/// Two columns side by side, or below each other where there is no room.
class TwoPanes extends StatelessWidget {
  const TwoPanes({super.key, required this.left, required this.right});

  final List<Widget> left;
  final List<Widget> right;

  Widget _pane(List<Widget> all) =>
      Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: YfSpace.cards, children: all);

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) => box.maxWidth < 720
        ? _pane([...left, ...right])
        : Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: YfSpace.l,
            children: [
              Expanded(flex: 65, child: _pane(left)),
              Expanded(flex: 35, child: _pane(right)),
            ],
          ),
  );
}

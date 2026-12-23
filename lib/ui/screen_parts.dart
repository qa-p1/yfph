import 'dart:math' as math;

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// The screens and windows of the computer.
class PcScreens {
  const PcScreens({this.displays = const [], this.windows = const [], this.asks = false});

  final List<Map<String, Object?>> displays;
  final List<Map<String, Object?>> windows;

  /// The computer shows its own list, and only there one can be chosen.
  final bool asks;

  Map<String, Object?>? get main =>
      displays.where((d) => d.yes('main')).firstOrNull ?? displays.firstOrNull;

  /// The display after [id], round and round.
  Map<String, Object?>? after(String id) {
    if (displays.isEmpty) return null;
    final now = displays.indexWhere((d) => d.str('id') == (id.isEmpty ? main?.str('id') : id));
    return displays[(now + 1) % displays.length];
  }
}

/// Asked again whenever a page that shows them opens.
final pcScreensProvider = FutureProvider.autoDispose<PcScreens>((ref) async {
  if (ref.watch(reachableProvider) == null) return const PcScreens();
  final v = await ref.watch(coreProvider).ask('screens.list');
  return PcScreens(displays: v.maps('displays'), windows: v.maps('windows'), asks: v.yes('asks'));
});

Map<String, Object?> displaySource(String id) => {'kind': 'display', 'id': id};
Map<String, Object?> windowSource(String id) => {'kind': 'window', 'id': id};

/// The id of the source in [settings], when it is of this [kind].
String? sourceId(Map<String, Object?> settings, String kind) => switch (settings['source']) {
  final Map<Object?, Object?> m when m['kind'] == kind => '${m['id'] ?? ''}',
  _ => null,
};

/// How large the extra screen for a phone should be: its own shape, with things as big as [room]
/// says. 100 is as big as on the phone itself, 200 fits twice as much each way.
Size extraSize(Size page, {double room = 150, double pixelRatio = 3}) {
  final most = page * pixelRatio;
  var s = page * (room / 100);
  if (s.width > most.width) s = most;
  // Computers do not go below this.
  final grow = math.max(640 / s.longestSide, 480 / s.shortestSide);
  if (grow > 1) s *= grow;
  return Size((s.width ~/ 2 * 2).toDouble(), (s.height ~/ 2 * 2).toDouble());
}

/// The slider shows percent. The computer takes megabits a second, 2 to 40, where the low end
/// matters most.
double sharpnessToPercent(double mbit) => ((mbit - 2) / 38 * 100).clamp(0, 100).toDouble();
double percentToSharpness(double percent) => (2 + percent / 100 * 38).roundToDouble();

/// Chooses a screen or window of the computer. Null when nothing was chosen.
Future<Map<String, Object?>?> pickSource(
  BuildContext context, {
  required String title,
  bool windows = true,
}) => showYfSheet<Map<String, Object?>>(
  context,
  builder: (context) => _SourceSheet(title: title, windows: windows),
);

class _SourceSheet extends ConsumerWidget {
  const _SourceSheet({required this.title, required this.windows});

  final String title;
  final bool windows;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final all = ref.watch(pcScreensProvider);
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.s,
      children: [
        Text(title, style: YfType.heading.copyWith(color: p.ink)),
        ...switch (all) {
          AsyncData(:final value) => [
            if (value.asks)
              Text(
                'This computer asks on its own screen what to show.',
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
            for (final d in value.displays)
              YfRow(
                icon: Ph.monitor,
                title: d.str('name'),
                detail: '${d.num0('width').round()} × ${d.num0('height').round()}',
                onTap: () => Navigator.of(context).pop(displaySource(d.str('id'))),
              ),
            if (windows)
              for (final w in value.windows)
                YfRow(
                  icon: iconForApp('${w.str('app')} ${w.str('title')}'),
                  title: w.str('app'),
                  detail: w.str('title') == w.str('app') ? null : w.str('title'),
                  onTap: () => Navigator.of(context).pop(windowSource(w.str('id'))),
                ),
            if (value.displays.isEmpty && value.windows.isEmpty)
              Text(
                'The computer found no screen to show.',
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
          ],
          AsyncError(:final error) => [
            Text(
              error is AppFailure ? error.message : 'The computer did not answer.',
              style: YfType.body.copyWith(color: p.warn),
            ),
            YfQuietButton(
              label: 'Try again',
              icon: Ph.arrowClockwise,
              onTap: () => ref.invalidate(pcScreensProvider),
            ),
          ],
          _ => [const LinearProgressIndicator()],
        },
      ],
    );
  }
}

/// The name of the computer this phone works with.
extension PcName on WidgetRef {
  Device? get pc => live.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;

  /// The same without listening, for what happens on a tap.
  Device? get pcNow =>
      read(coreProvider).now.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
  String get pcName => pc?.name ?? 'your computer';

  /// What a source like `{kind: window, id: …}` is called.
  String sourceName(Map<String, Object?> source) {
    final all = watch(pcScreensProvider).value;
    final id = source.str('id');
    if (source['kind'] == 'window') {
      final w = all?.windows.where((w) => w.str('id') == id).firstOrNull;
      return w == null ? 'A window' : w.str('app');
    }
    final d = id.isEmpty ? all?.main : all?.displays.where((d) => d.str('id') == id).firstOrNull;
    return d == null ? 'The main screen' : d.str('name');
  }
}

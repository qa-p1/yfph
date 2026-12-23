import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/screens/screen_parts.dart';
import 'package:yfph/ui/desk_map.dart';
import 'package:yfph/ui/parts.dart';

/// The phone as a second screen: extend, mirror, or one app (`Screens.png`).
class ScreensScreen extends ConsumerWidget {
  const ScreensScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final v = ref.roleSettings(RoleId.screen);
    final mode = v.str('mode', 'extend');
    final list = ref.watch(pcScreensProvider);
    final reach = ref.watch(reachableProvider) != null;
    final problem = ref.myRole(RoleId.screen).problem;
    void set(Map<String, Object?> patch) => ref.setRole(RoleId.screen, patch);

    final app = sourceId(v, 'window');
    final ready = reach && (mode != 'app' || app != null || (list.value?.asks ?? false));
    return YfPage(
      title: 'Second screen',
      bottom: YfPrimaryButton(
        label: mode == 'app' && !ready && reach ? 'Pick a window first' : 'Start second screen',
        trailing: ref.pc?.via,
        onTap: ready ? () => context.push('/extended') : null,
      ),
      children: [
        YfSegmented<String>(
          values: const ['extend', 'mirror', 'app'],
          labels: const ['Extend', 'Mirror', 'Just one app'],
          value: mode,
          onChanged: (m) => set({
            'mode': m,
            if (m == 'mirror' && sourceId(v, 'display') == null) 'source': displaySource(''),
          }),
        ),
        if (problem != null)
          FailureCard(
            failure: problem,
            onFix: () =>
                tryIt(context, () => ref.read(coreProvider).run(const RunSetup('screens'))),
          ),
        if (!reach)
          const YfCard(
            child: YfRow(
              icon: Ph.plugs,
              title: 'No computer connected',
              detail: 'Connect to one, and this phone can be its screen.',
              trailing: SizedBox.shrink(),
            ),
          )
        else
          switch (mode) {
            'mirror' => _Mirror(list: list, chosen: sourceId(v, 'display') ?? '', set: set),
            'app' => _OneApp(list: list, chosen: app, set: set),
            _ => _Extend(list: list, v: v, set: set),
          },
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.handTap,
            title: 'Touch works like a mouse',
            value: v.yes('touch', or: true),
            onChanged: (x) => set({'touch': x}),
          ),
          YfSwitchRow(
            icon: Ph.penNib,
            title: 'Pen pressure',
            value: v.yes('pressure', or: true),
            onChanged: (x) => set({'pressure': x}),
          ),
          YfSwitchRow(
            icon: Ph.deviceRotate,
            title: 'Turn with the phone',
            value: v.yes('turn', or: true),
            onChanged: (x) => set({'turn': x}),
          ),
        ]),
        YfCard.rows([
          LiveSlider(
            label: 'Sharpness',
            icon: Ph.monitor,
            value: sharpnessToPercent(v.num0('sharpness', 16)),
            onChanged: (x) => set({'sharpness': percentToSharpness(x)}),
          ),
          LiveSlider(
            label: 'Smoothness',
            icon: Ph.gauge,
            min: 10,
            max: 60,
            unit: 'fps',
            value: v.num0('fps', 60),
            onChanged: (x) => set({'fps': x.round()}),
          ),
          if (mode == 'extend')
            LiveSlider(
              label: 'Room',
              icon: Ph.arrowsOut,
              min: 100,
              max: 250,
              value: v.num0('room', 150),
              onChanged: (x) => set({'room': x.round()}),
            ),
        ], gap: 0),
        Row(
          spacing: YfSpace.cards,
          children: [
            Expanded(
              child: YfQuietButton(
                icon: Ph.deviceMobile,
                label: 'Control the PC',
                onPage: true,
                onTap: () => context.push('/remote'),
              ),
            ),
            Expanded(
              child: YfQuietButton(
                icon: Ph.gridFour,
                label: 'Video wall',
                onPage: true,
                onTap: () => context.push('/wall'),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// The slider shows percent. The computer takes megabits a second, 2 to 40, where the low end
/// matters most.
double sharpnessToPercent(double mbit) => ((mbit - 2) / 38 * 100).clamp(0, 100).toDouble();
double percentToSharpness(double percent) => (2 + percent / 100 * 38).roundToDouble();

typedef _Set = void Function(Map<String, Object?> patch);

class _Extend extends StatelessWidget {
  const _Extend({required this.list, required this.v, required this.set});

  final AsyncValue<PcScreens> list;
  final Map<String, Object?> v;
  final _Set set;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final page = MediaQuery.sizeOf(context);
    final size = extraSize(page.flipped, room: v.num0('room', 150));
    final displays = list.value?.displays ?? const <Map<String, Object?>>[];
    final side = Side.of(v['side']);
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Drag to match your desk', style: YfType.strong.copyWith(color: p.ink)),
          if (list.isLoading && displays.isEmpty)
            const SizedBox(height: 210, child: Center(child: CircularProgressIndicator()))
          else if (displays.isEmpty)
            Text(
              'The computer did not say where its screens are. It puts the phone to the right.',
              style: YfType.body.copyWith(color: p.inkSoft),
            )
          else
            DeskMap(
              screens: [
                for (final d in displays)
                  DeskScreen(
                    id: d.str('id'),
                    name: d.str('name'),
                    detail: '${d.num0('width').round()} × ${d.num0('height').round()}',
                    at: Rect.fromLTWH(
                      d.num0('x'),
                      d.num0('y'),
                      d.num0('width', 1920),
                      d.num0('height', 1080),
                    ),
                  ),
                DeskScreen(
                  id: 'me',
                  name: page.shortestSide >= 600 ? 'Tablet' : 'Phone',
                  detail: side.label,
                  size: size,
                  side: side,
                  beside: v.str('beside'),
                ),
              ],
              onMoved: (_, beside, to) => set({'side': to.name, 'beside': beside}),
            ),
        ],
      ),
    );
  }
}

class _Mirror extends StatelessWidget {
  const _Mirror({required this.list, required this.chosen, required this.set});

  final AsyncValue<PcScreens> list;
  final String chosen;
  final _Set set;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final all = list.value;
    final displays = all?.displays ?? const <Map<String, Object?>>[];
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Shows the same picture', style: YfType.strong.copyWith(color: p.ink)),
          if (all?.asks ?? false)
            Text(
              'The computer asks on its own screen which one to show.',
              style: YfType.body.copyWith(color: p.inkSoft),
            )
          else
            for (final d in displays)
              YfRow(
                icon: Ph.monitor,
                title: d.str('name'),
                detail: '${d.num0('width').round()} × ${d.num0('height').round()}',
                trailing: (chosen.isEmpty ? d.yes('main') : d.str('id') == chosen)
                    ? const YfPill('Showing', accent: true)
                    : const SizedBox.shrink(),
                onTap: () => set({'source': displaySource(d.str('id'))}),
              ),
        ],
      ),
    );
  }
}

class _OneApp extends ConsumerWidget {
  const _OneApp({required this.list, required this.chosen, required this.set});

  final AsyncValue<PcScreens> list;
  final String? chosen;
  final _Set set;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final all = list.value;
    final windows = all?.windows ?? const <Map<String, Object?>>[];
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Row(
            children: [
              Expanded(
                child: Text('Pick a window', style: YfType.strong.copyWith(color: p.ink)),
              ),
              YfIconButton(
                icon: Ph.arrowClockwise,
                label: 'Look again',
                onTap: () => ref.invalidate(pcScreensProvider),
              ),
            ],
          ),
          if (all?.asks ?? false)
            Text(
              'The computer asks on its own screen which window to show.',
              style: YfType.body.copyWith(color: p.inkSoft),
            )
          else if (list.isLoading && windows.isEmpty)
            const LinearProgressIndicator()
          else if (windows.isEmpty)
            Text(
              'No windows are open. Open an app on the computer and look again.',
              style: YfType.body.copyWith(color: p.inkSoft),
            )
          else
            for (final w in windows)
              YfRow(
                icon: iconForApp('${w.str('app')} ${w.str('title')}'),
                title: w.str('app').isEmpty ? w.str('title') : w.str('app'),
                detail: w.str('id') == chosen
                    ? 'Stays here, frees your monitor'
                    : w.str('title') == w.str('app')
                    ? null
                    : w.str('title'),
                trailing: w.str('id') == chosen
                    ? const YfPill('Showing', accent: true)
                    : const SizedBox.shrink(),
                onTap: () => set({'source': windowSource(w.str('id'))}),
              ),
        ],
      ),
    );
  }
}

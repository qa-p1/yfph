import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/core/wake.dart';
import 'package:yfph/phone/stats/is_it_you.dart';
import 'package:yfph/ui/parts.dart';

/// How the computer is doing, and its power (`Stats.png`, always dark).
class StatsScreen extends ConsumerWidget {
  const StatsScreen({super.key});

  static String _onFor(double minutes) => minutes < 60
      ? 'On for ${minutes.round()} min'
      : minutes < 48 * 60
      ? 'On for ${minutes ~/ 60} h'
      : 'On for ${minutes ~/ (24 * 60)} days';

  static String _size(double gb) =>
      gb >= 1000 ? '${(gb / 1000).toStringAsFixed(1)} TB' : '${gb.round()} GB';

  Future<void> _power(BuildContext context, WidgetRef ref, String act, {int after = 0}) => tryIt(
    context,
    () => ref.read(coreProvider).ask('power.do', {'do': act, if (after > 0) 'after': after}),
  );

  Future<void> _wake(BuildContext context, WidgetRef ref) async {
    final ok = await Wake.of(ref.read(coreProvider)).now();
    if (!context.mounted) return;
    say(
      context,
      ok
          ? 'Wake call sent. It can take a minute.'
          : 'This phone has not learned how to wake the computer yet. Connect once first.',
    );
  }

  Future<void> _later(BuildContext context, WidgetRef ref) async {
    final minutes = await showYfSheet<int>(
      context,
      builder: (context) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Shut down in', style: YfType.heading.copyWith(color: context.yf.ink)),
          for (final (m, t) in const [
            (15, '15 minutes'),
            (30, '30 minutes'),
            (60, '1 hour'),
            (120, '2 hours'),
          ])
            YfRow(icon: Ph.timer, title: t, onTap: () => Navigator.of(context).pop(m)),
        ],
      ),
    );
    if (minutes != null && context.mounted) {
      await _power(context, ref, 'shut_down', after: minutes * 60);
    }
  }

  /// Only after a fingerprint or a face, so that a phone somebody finds opens nothing.
  Future<void> _unlock(BuildContext context, WidgetRef ref) async {
    final mine = ref.read(isItYouProvider);
    await tryIt(context, () async {
      if (!await mine('Unlock your computer')) {
        throw AppFailure(FailureCode.refused, 'This needs your fingerprint or face.');
      }
      await ref.read(coreProvider).ask('power.do', {'do': 'unlock'});
    });
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = ref.live;
    final core = ref.watch(coreProvider);
    final pc = s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final reachable = ref.watch(reachableProvider) != null;
    final v = ref.watch(topicProvider('stats'));
    final power = ref.watch(topicProvider('power'));
    final heatWarning = ref.kept('stats.warn', true);

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        final top = v?.maps('top') ?? const <Map<String, Object?>>[];
        final free = v?.num0('disk_free_gb') ?? 0;
        final total = v?.num0('disk_total_gb') ?? 0;
        final pending = power?.str('do') ?? '';
        return YfPage(
          title: pc?.name ?? 'Computer',
          actions: [if (v != null) YfPill(_onFor(v.num0('uptime_minutes')), accent: true)],
          children: [
            if (!reachable)
              YfEmpty(
                icon: Ph.moon,
                title: pc == null ? 'No computer connected' : '${pc.name} is off or away',
                detail: pc == null
                    ? 'Connect a computer to see how it is doing.'
                    : 'Wake it below when it sleeps. This works at home, over your own network.',
              )
            else if (v == null)
              const SizedBox(height: 220, child: Center(child: CircularProgressIndicator()))
            else ...[
              GridView.count(
                crossAxisCount: 2,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 1.45,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  _Metric(
                    icon: Ph.cpu,
                    label: 'Processor',
                    value: '${v.num0('cpu').round()}%',
                    part: v.num0('cpu') / 100,
                  ),
                  if (v['gpu'] is num)
                    _Metric(
                      icon: Ph.graphicsCard,
                      label: 'Graphics',
                      value: '${v.num0('gpu').round()}%',
                      part: v.num0('gpu') / 100,
                    ),
                  _Metric(
                    icon: Ph.memory,
                    label: 'Memory',
                    value: '${v.num0('memory').round()}%',
                    part: v.num0('memory') / 100,
                  ),
                  if (v['temp'] is num)
                    _Metric(
                      icon: Ph.thermometer,
                      label: 'Heat',
                      value: '${v.num0('temp').round()}°',
                      part: v.num0('temp') / 100,
                      warm: true,
                    ),
                  _Metric(
                    icon: Ph.arrowsDownUp,
                    label: 'Network',
                    value: v.num0('net_mb_s') < 10
                        ? '${v.num0('net_mb_s').toStringAsFixed(1)} MB/s'
                        : '${v.num0('net_mb_s').round()} MB/s',
                    part: v.num0('net_mb_s') / 120,
                  ),
                  if (total > 0)
                    _Metric(
                      icon: Ph.hardDrives,
                      label: 'Free on disk',
                      value: _size(free),
                      part: 1 - free / total,
                    ),
                ],
              ),
              YfCard.rows([
                if (v['temp'] is num)
                  YfSwitchRow(
                    icon: Ph.warning,
                    title: 'Tell me above 85°',
                    value: heatWarning,
                    onChanged: (x) {
                      ref.keep('stats.warn', x);
                      core.hint('stats.warn', {'above': x ? 85 : null});
                    },
                  ),
                if (top.isNotEmpty)
                  YfRow(
                    icon: Ph.appWindow,
                    title: 'Using the most',
                    detail: [
                      for (final t in top.take(3)) '${t.str('name')} ${t.num0('cpu_pct').round()}%',
                    ].join(', '),
                    trailing: const SizedBox.shrink(),
                  ),
              ]),
            ],
            const YfSection('Power'),
            if (pending.isNotEmpty)
              YfCard(
                color: p.warnSoft,
                child: Row(
                  spacing: YfSpace.m,
                  children: [
                    Icon(Ph.warning, color: p.warn),
                    Expanded(
                      child: Text(
                        '${_names[pending] ?? pending} in ${_time(power!.num0('in'))}',
                        style: YfType.strong.copyWith(color: p.ink),
                      ),
                    ),
                    InlineButton(label: 'Cancel', onTap: () => core.hint('power.cancel')),
                  ],
                ),
              ),
            LayoutBuilder(
              builder: (context, box) => GridView.count(
                crossAxisCount: box.maxWidth < MediaQuery.textScalerOf(context).scale(270) ? 2 : 3,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 1.3,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  for (final (icon, label, act) in <(IconData, String, VoidCallback)>[
                    if (reachable) ...[
                      if (power?.yes('unlock') ?? false)
                        (Ph.lockOpen, 'Unlock', () => unawaited(_unlock(context, ref))),
                      (Ph.lock, 'Lock', () => unawaited(_power(context, ref, 'lock'))),
                      (Ph.moon, 'Sleep', () => unawaited(_power(context, ref, 'sleep'))),
                    ],
                    (Ph.sunHorizon, 'Wake', () => unawaited(_wake(context, ref))),
                    if (reachable) ...[
                      (Ph.arrowClockwise, 'Restart', () => _power(context, ref, 'restart')),
                      (Ph.power, 'Shut down', () => _power(context, ref, 'shut_down')),
                      (Ph.timer, 'In a while', () => unawaited(_later(context, ref))),
                    ],
                  ])
                    _PowerTile(icon: icon, label: label, onTap: act),
                ],
              ),
            ),
            YfCard.rows([
              YfSwitchRow(
                icon: Ph.personSimpleWalk,
                title: 'Lock when I walk away',
                detail: 'Counts your steps while yfph is open or in use',
                value: ref.kept('walk_lock', false),
                onChanged: (x) => ref.keep('walk_lock', x),
              ),
              YfSwitchRow(
                icon: Ph.house,
                title: 'Wake when I get home',
                detail: 'When you open yfph on your home Wi-Fi',
                value: ref.kept('wake_home', false),
                onChanged: (x) => ref.keep('wake_home', x),
              ),
            ]),
          ],
        );
      },
    );
  }

  static const _names = {
    'lock': 'Locks',
    'sleep': 'Sleeps',
    'restart': 'Restarts',
    'shut_down': 'Shuts down',
  };

  static String _time(double s) => s < 90 ? '${s.round()} s' : '${(s / 60).ceil()} min';
}

class _Metric extends StatelessWidget {
  const _Metric({
    required this.icon,
    required this.label,
    required this.value,
    required this.part,
    this.warm = false,
  });

  final IconData icon;
  final String label;
  final String value;
  final double part;
  final bool warm;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Semantics(
      label: '$label $value',
      excludeSemantics: true,
      child: YfCard(
        progress: part.clamp(0.02, 1.0),
        color: warm && part > 0.6 ? p.warnSoft : p.surface,
        child: MediaQuery.withClampedTextScaling(
          maxScaleFactor: 1.15,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              Row(
                spacing: YfSpace.s,
                children: [
                  Icon(icon, size: 18, color: p.inkSoft),
                  Expanded(
                    child: Text(
                      label,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: YfType.caption.copyWith(color: p.inkSoft),
                    ),
                  ),
                ],
              ),
              FittedBox(
                fit: BoxFit.scaleDown,
                alignment: Alignment.bottomLeft,
                child: Text(value, style: YfType.headline.copyWith(color: p.ink)),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _PowerTile extends StatelessWidget {
  const _PowerTile({required this.icon, required this.label, required this.onTap});

  final IconData icon;
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPress(
      onTap: onTap,
      color: p.surface,
      radius: YfRadii.card,
      label: label,
      haptic: true,
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          spacing: YfSpace.s,
          children: [
            Icon(icon, size: 24, color: p.accent),
            Text(
              label,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: YfType.caption.copyWith(color: p.ink),
            ),
          ],
        ),
      ),
    );
  }
}

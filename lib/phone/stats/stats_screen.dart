import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// PC telemetry snapshot shown on `StatsScreen`. Optional fields hide their tiles cleanly when absent.
class PcStatsData {
  const PcStatsData({
    this.cpuPct = 31,
    this.gpuPct = 58,
    this.memoryPct = 74,
    this.tempC = 62,
    this.netMbPerSec = 48,
    this.diskFreeGb = 212,
    this.uptimeHours = 6,
    this.topApp = 'Game, 41% graphics',
  });

  final double cpuPct;
  final double? gpuPct;
  final double memoryPct;
  final double? tempC;
  final double netMbPerSec;
  final double diskFreeGb;
  final int uptimeHours;
  final String topApp;
}

/// Computer stats monitor & power controls screen (`Stats.png`, always dark, K3).
class StatsScreen extends ConsumerStatefulWidget {
  const StatsScreen({super.key, this.stats = const PcStatsData()});

  final PcStatsData stats;

  @override
  ConsumerState<StatsScreen> createState() => _StatsScreenState();
}

class _StatsScreenState extends ConsumerState<StatsScreen> {
  bool _warnAbove85 = true;
  bool _walkAwayLock = true;
  bool _wakeAtHome = false;
  String? _pendingPower;
  int _countdown = 0;
  Timer? _countdownTimer;

  @override
  void dispose() {
    _countdownTimer?.cancel();
    super.dispose();
  }

  void _schedulePower(String action) {
    _countdownTimer?.cancel();
    setState(() {
      _pendingPower = action;
      _countdown = 10;
    });
    _countdownTimer = Timer.periodic(const Duration(seconds: 1), (t) {
      if (!mounted) {
        t.cancel();
        return;
      }
      if (_countdown <= 1) {
        t.cancel();
        setState(() {
          _pendingPower = null;
          _countdown = 0;
        });
      } else {
        setState(() => _countdown -= 1);
      }
    });
  }

  void _cancelPower() {
    _countdownTimer?.cancel();
    setState(() {
      _pendingPower = null;
      _countdown = 0;
    });
  }

  void _instantPower(String label) {
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text('$label sent to computer')));
  }

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final pc = state.devices.where((d) => d.kind.isComputer).firstOrNull;
    final pcName = pc?.name ?? 'Desk PC';
    final isLinuxPc = pc?.kind == DeviceKind.linux;
    final s = widget.stats;

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final tiles = <Widget>[
            _MetricTile(
              icon: Ph.cpu,
              label: 'Processor',
              value: '${s.cpuPct.round()}%',
              progress: s.cpuPct / 100,
            ),
            if (s.gpuPct != null)
              _MetricTile(
                icon: Ph.graphicsCard,
                label: 'Graphics',
                value: '${s.gpuPct!.round()}%',
                progress: s.gpuPct! / 100,
              ),
            _MetricTile(
              icon: Ph.memory,
              label: 'Memory',
              value: '${s.memoryPct.round()}%',
              progress: s.memoryPct / 100,
            ),
            if (s.tempC != null)
              _MetricTile(
                icon: Ph.thermometer,
                label: 'Heat',
                value: '${s.tempC!.round()}°',
                progress: (s.tempC! / 100).clamp(0.0, 1.0),
                warm: true,
              ),
            _MetricTile(
              icon: Ph.arrowsDownUp,
              label: 'Network',
              value: '${s.netMbPerSec.round()} MB/s',
              progress: (s.netMbPerSec / 120).clamp(0.05, 1.0),
            ),
            _MetricTile(
              icon: Ph.hardDrives,
              label: 'Disk',
              value: '${s.diskFreeGb.round()} GB',
              progress: 0.72,
            ),
          ];

          return YfPage(
            title: pcName,
            actions: [YfPill('On for ${s.uptimeHours} h', accent: true)],
            children: [
              GridView.count(
                crossAxisCount: 2,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 1.25,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: tiles,
              ),

              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.warning,
                  title: 'Tell me above 85°',
                  value: _warnAbove85,
                  onChanged: (v) => setState(() => _warnAbove85 = v),
                ),
                YfRow(icon: Ph.appWindow, title: 'Using the most', detail: s.topApp),
              ]),

              const YfSection('Power'),
              if (_pendingPower != null)
                YfCard(
                  color: p.warnSoft,
                  child: Row(
                    spacing: YfSpace.m,
                    children: [
                      Icon(Ph.warning, color: p.warn),
                      Expanded(
                        child: Text(
                          '$_pendingPower in $_countdown s',
                          style: YfType.strong.copyWith(color: p.ink),
                        ),
                      ),
                      YfQuietButton(
                        label: 'Cancel',
                        expand: false,
                        danger: true,
                        onTap: _cancelPower,
                      ),
                    ],
                  ),
                ),
              GridView.count(
                crossAxisCount: 3,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 1.05,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  _PowerTile(icon: Ph.lock, label: 'Lock', onTap: () => _instantPower('Lock')),
                  _PowerTile(icon: Ph.moon, label: 'Sleep', onTap: () => _instantPower('Sleep')),
                  _PowerTile(
                    icon: Ph.sunHorizon,
                    label: 'Wake',
                    onTap: () => _instantPower('Wake-on-LAN'),
                  ),
                  _PowerTile(
                    icon: Ph.arrowClockwise,
                    label: 'Restart',
                    onTap: () => _schedulePower('Restart'),
                  ),
                  _PowerTile(
                    icon: Ph.power,
                    label: 'Shut down',
                    onTap: () => _schedulePower('Shut down'),
                  ),
                  _PowerTile(
                    icon: Ph.timer,
                    label: 'In 30 min',
                    onTap: () => _instantPower('30-minute timer'),
                  ),
                ],
              ),

              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.personSimpleWalk,
                  title: 'Lock when I walk away',
                  detail: 'Uses Bluetooth distance',
                  value: _walkAwayLock,
                  onChanged: (v) {
                    setState(() => _walkAwayLock = v);
                    core.run(SaveSettings({'walk_away_lock': v}));
                  },
                ),
                YfSwitchRow(
                  icon: Ph.house,
                  title: 'Wake when I get home',
                  value: _wakeAtHome,
                  onChanged: (v) {
                    setState(() => _wakeAtHome = v);
                    core.run(SaveSettings({'wake_at_home': v}));
                  },
                ),
                if (isLinuxPc)
                  YfRow(
                    icon: Ph.fingerprint,
                    title: 'Unlock from phone',
                    detail: 'Uses Linux session unlock after fingerprint',
                    onTap: () => _instantPower('Unlock'),
                  ),
              ]),
            ],
          );
        },
      ),
    );
  }
}

class _MetricTile extends StatelessWidget {
  const _MetricTile({
    required this.icon,
    required this.label,
    required this.value,
    required this.progress,
    this.warm = false,
  });

  final IconData icon;
  final String label;
  final String value;
  final double progress;
  final bool warm;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfCard(
      progress: progress.clamp(0.05, 1.0),
      color: warm ? p.warnSoft : p.surface,
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Row(
              spacing: YfSpace.xs,
              children: [
                Icon(icon, size: 16, color: warm ? p.warn : p.inkSoft),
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
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          spacing: YfSpace.s,
          children: [
            Icon(icon, size: 22, color: p.accent),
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

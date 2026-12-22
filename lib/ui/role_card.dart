import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/roles.dart';

/// A single role tile on Home's 2-column grid matching `prototype/screens/Home.png`.
class RoleCard extends StatelessWidget {
  const RoleCard({
    super.key,
    required this.role,
    this.status,
    required this.onTap,
    this.disabled = false,
  });

  final RoleId role;
  final RoleStatus? status;
  final VoidCallback? onTap;
  final bool disabled;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final meta = roleMetas[role]!;
    final run = status?.run ?? RoleRun.off;
    final isLive = run == RoleRun.on || run == RoleRun.starting;
    final isPaused = run == RoleRun.paused;
    final isFailed = run == RoleRun.failed;

    final subtitle = _describe(meta, status);
    final tideProgress = isLive ? (role == RoleId.camera ? 0.72 : 0.46) : null;

    return Opacity(
      opacity: disabled ? 0.55 : 1.0,
      child: YfCard(
        onTap: onTap,
        progress: tideProgress,
        active: isLive,
        padding: const EdgeInsets.all(14),
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 88),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            spacing: YfSpace.m,
            children: [
              Row(
                spacing: YfSpace.xs,
                children: [
                  YfBadge(meta.icon, filled: isLive),
                  if (isLive || isPaused || isFailed)
                    Expanded(
                      child: Align(
                        alignment: AlignmentDirectional.centerEnd,
                        child: FittedBox(
                          fit: BoxFit.scaleDown,
                          child: isLive
                              ? const YfLive('On')
                              : isPaused
                              ? const YfPill('Paused')
                              : const YfLive('Check'),
                        ),
                      ),
                    ),
                ],
              ),
              Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 2,
                children: [
                  Text(
                    meta.title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: YfType.strong.copyWith(color: p.ink),
                  ),
                  Text(
                    subtitle,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: YfType.caption.copyWith(color: isFailed ? p.warn : p.inkSoft),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }

  String _describe(RoleMeta meta, RoleStatus? status) {
    if (status == null || status.run == RoleRun.off) return meta.homeSubtitle;
    if (status.run == RoleRun.starting) return 'Starting…';
    if (status.run == RoleRun.paused) return 'Reconnecting';
    if (status.run == RoleRun.failed) return status.problem?.message ?? 'Needs attention';
    if (role == RoleId.camera) {
      final res = status.settings['res'] ?? 1080;
      final used = status.usedBy;
      return used != null ? '${res}p to $used' : '${res}p live';
    }
    if (role == RoleId.mic) {
      if (status.settings['muted'] == true) return 'Muted';
      return status.settings['denoise'] == true ? 'Noise removed' : 'Live';
    }
    if (status.usedBy != null) return 'In ${status.usedBy}';
    return meta.homeSubtitle;
  }
}

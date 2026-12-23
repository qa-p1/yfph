import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

class _CamSource {
  const _CamSource({
    required this.id,
    required this.name,
    required this.detail,
    required this.icon,
  });

  final String id;
  final String name;
  final String detail;
  final IconData icon;
}

/// Multi-camera director screen (`Multicam.png`, always dark, V1).
class MulticamScreen extends ConsumerStatefulWidget {
  const MulticamScreen({super.key});

  @override
  ConsumerState<MulticamScreen> createState() => _MulticamScreenState();
}

class _MulticamScreenState extends ConsumerState<MulticamScreen> {
  String _activeId = 'front';
  bool _pip = true;
  bool _autoCut = false;
  bool _fade = true;

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final pcName = state.devices.where((d) => d.kind.isComputer).firstOrNull?.name ?? 'Desk PC';
    final otherPhones = state.devices.where((d) => d.kind.isPhone && d.id != state.me.id).toList();

    final sources = <_CamSource>[
      const _CamSource(id: 'front', name: 'Front', detail: 'This phone', icon: Ph.videoCamera),
      if (otherPhones.isNotEmpty)
        _CamSource(
          id: otherPhones[0].id,
          name: 'Desk',
          detail:
              '${otherPhones[0].name}${otherPhones[0].battery != null ? ', ${otherPhones[0].battery}%' : ''}',
          icon: Ph.deviceMobile,
        )
      else
        const _CamSource(id: 'desk', name: 'Desk', detail: 'Old phone, 81%', icon: Ph.deviceMobile),
      if (otherPhones.length > 1)
        _CamSource(
          id: otherPhones[1].id,
          name: 'Room',
          detail:
              '${otherPhones[1].name}${otherPhones[1].battery != null ? ', ${otherPhones[1].battery}%' : ''}',
          icon: Ph.deviceTablet,
        )
      else
        const _CamSource(id: 'room', name: 'Room', detail: 'iPad, 64%', icon: Ph.deviceTablet),
      _CamSource(id: 'pc_screen', name: 'PC screen', detail: pcName, icon: Ph.monitor),
    ];

    void syncDirector() {
      core.run(
        ChangeRole(state.me.id, RoleId.camera, {
          'director_active': _activeId,
          'director_pip': _pip,
          'director_auto': _autoCut,
          'director_fade': _fade,
        }),
      );
    }

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          final current = sources.where((s) => s.id == _activeId).firstOrNull ?? sources.first;
          return YfPage(
            title: 'Multi-camera',
            actions: const [YfLive('Streaming')],
            children: [
              // Large program preview with PiP inset
              AspectRatio(
                aspectRatio: 1.25,
                child: Container(
                  decoration: BoxDecoration(
                    color: p.surface,
                    borderRadius: BorderRadius.circular(YfRadii.picture),
                  ),
                  clipBehavior: Clip.antiAlias,
                  child: Stack(
                    fit: StackFit.expand,
                    children: [
                      Center(
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          spacing: YfSpace.s,
                          children: [
                            Icon(current.icon, size: 52, color: p.accent),
                            Text(current.name, style: YfType.heading.copyWith(color: p.ink)),
                            Text(current.detail, style: YfType.caption.copyWith(color: p.inkSoft)),
                          ],
                        ),
                      ),
                      if (_pip)
                        Positioned(
                          right: YfSpace.m,
                          bottom: YfSpace.m,
                          child: Container(
                            width: 82,
                            height: 108,
                            decoration: BoxDecoration(
                              color: p.raised,
                              borderRadius: BorderRadius.circular(YfRadii.chip),
                              border: Border.all(color: p.line, width: 2),
                            ),
                            child: Column(
                              mainAxisAlignment: MainAxisAlignment.center,
                              spacing: YfSpace.xs,
                              children: [
                                Icon(Ph.article, size: 24, color: p.ink),
                                Text('PiP', style: YfType.small.copyWith(color: p.inkSoft)),
                              ],
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
              ),

              const YfSection('Tap to cut'),
              GridView.count(
                crossAxisCount: 2,
                mainAxisSpacing: YfSpace.cards,
                crossAxisSpacing: YfSpace.cards,
                childAspectRatio: 1.15,
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                children: [
                  for (final s in sources)
                    _SourceTile(
                      source: s,
                      selected: s.id == _activeId,
                      onTap: () {
                        setState(() => _activeId = s.id);
                        syncDirector();
                      },
                    ),
                ],
              ),

              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.pictureInPicture,
                  title: 'Picture in picture',
                  detail: 'Small camera in the corner',
                  value: _pip,
                  onChanged: (v) {
                    setState(() => _pip = v);
                    syncDirector();
                  },
                ),
                YfSwitchRow(
                  icon: Ph.waveform,
                  title: 'Cut to whoever talks',
                  value: _autoCut,
                  onChanged: (v) {
                    setState(() => _autoCut = v);
                    syncDirector();
                  },
                ),
                YfSwitchRow(
                  icon: Ph.gitMerge,
                  title: 'Fade between cameras',
                  value: _fade,
                  onChanged: (v) {
                    setState(() => _fade = v);
                    syncDirector();
                  },
                ),
              ]),

              YfQuietButton(
                icon: Ph.plus,
                label: 'Add another device',
                onPage: true,
                onTap: () => context.push('/pair'),
              ),
            ],
          );
        },
      ),
    );
  }
}

class _SourceTile extends StatelessWidget {
  const _SourceTile({required this.source, required this.selected, required this.onTap});

  final _CamSource source;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPress(
      onTap: onTap,
      selected: selected,
      label: 'Cut to ${source.name}',
      color: selected ? p.accent : p.surface,
      radius: YfRadii.card,
      haptic: true,
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.s),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: Container(
                  width: double.infinity,
                  decoration: BoxDecoration(
                    color: selected ? p.bg.withValues(alpha: 0.25) : p.raised,
                    borderRadius: BorderRadius.circular(YfRadii.chip),
                  ),
                  child: Icon(source.icon, size: 30, color: selected ? p.onAccent : p.inkSoft),
                ),
              ),
              const SizedBox(height: YfSpace.s),
              Text(
                source.name,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: YfType.strong.copyWith(color: selected ? p.onAccent : p.ink),
              ),
              Text(
                source.detail,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: YfType.small.copyWith(
                  color: selected ? p.onAccent.withValues(alpha: 0.8) : p.inkSoft,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/camera/camera_look_screen.dart';
import 'package:yfph/ui/parts.dart';

/// The name that the computer's own screen has among the cameras.
const screenSource = 'screen';

/// One thing that can be shown.
class CamSource {
  const CamSource({
    required this.id,
    required this.name,
    required this.detail,
    required this.icon,
    required this.on,
  });

  final String id;
  final String name;
  final String detail;
  final IconData icon;
  final bool on;

  static List<CamSource> of(CoreState s, String pcName, {required bool screenOn}) {
    bool live(String id) => const {
      RoleRun.on,
      RoleRun.starting,
      RoleRun.paused,
    }.contains(s.roles[id]?[RoleId.camera]?.run);
    final others = s.devices.where((d) => d.kind.isPhone && d.id != s.me.id);
    return [
      if (s.me.kind.isPhone)
        CamSource(
          id: s.me.id,
          name: 'This phone',
          detail: s.me.battery == null ? s.me.name : '${s.me.battery}%',
          icon: Ph.deviceMobile,
          on: live(s.me.id),
        ),
      for (final d in others)
        if (d.link == LinkStatus.connected || live(d.id))
          CamSource(
            id: d.id,
            name: d.name,
            detail: d.battery == null ? 'Connected' : '${d.battery}%',
            icon: Ph.deviceMobileCamera,
            on: live(d.id),
          ),
      CamSource(
        id: screenSource,
        name: 'PC screen',
        detail: pcName,
        icon: Ph.monitor,
        on: screenOn,
      ),
    ];
  }
}

/// What the cameras of all phones share.
Map<String, Object?> directorSettings(CoreState s) {
  for (final r in s.roles.values) {
    final cam = r[RoleId.camera];
    if (cam != null && cam.run != RoleRun.off) return cam.settings;
  }
  return const {};
}

/// Several cameras at once: tap one and it is what the call sees (`Multicam.png`, always dark).
class MulticamScreen extends ConsumerStatefulWidget {
  const MulticamScreen({super.key});

  @override
  ConsumerState<MulticamScreen> createState() => _MulticamScreenState();
}

class _MulticamScreenState extends ConsumerState<MulticamScreen> {
  CoreApi get _core => ref.read(coreProvider);

  Future<void> _tap(CamSource s, String? active) => tryIt(context, () async {
    if (!s.on) {
      if (s.id == screenSource) {
        await _core.ask('director', {'with_screen': true});
      } else {
        await _core.run(StartRole(s.id, RoleId.camera, const {}));
      }
    }
    await _core.ask('director', {'active': s.id});
  });

  void _direct(Map<String, Object?> patch) => _core.hint('director', patch);

  @override
  Widget build(BuildContext context) {
    final s = ref.live;
    final v = directorSettings(s);
    final pc = s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final sources = CamSource.of(s, pc?.name ?? 'Your computer', screenOn: v.yes('with_screen'));
    final on = [
      for (final c in sources)
        if (c.on) c,
    ];
    final active = on.where((c) => c.id == v.str('active')).firstOrNull ?? on.firstOrNull;
    final pip = switch (v['pip']) {
      final Map<Object?, Object?> m => {for (final e in m.entries) '${e.key}': e.value},
      _ => null,
    };
    final small = pip == null ? null : on.where((c) => c.id == pip.str('source')).firstOrNull;
    final spare = on.where((c) => c.id != active?.id).firstOrNull;

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        return YfPage(
          title: 'Multi-camera',
          actions: [if (active != null) const YfLive('Live')],
          children: [
            AspectRatio(
              aspectRatio: 16 / 10,
              child: ClipRRect(
                borderRadius: BorderRadius.circular(YfRadii.picture),
                child: active == null
                    ? ColoredBox(
                        color: p.surface,
                        child: Center(
                          child: Text(
                            'Tap a camera to start',
                            style: YfType.strong.copyWith(color: p.inkSoft),
                          ),
                        ),
                      )
                    : Stack(
                        fit: StackFit.expand,
                        children: [
                          LookPicture(key: ValueKey(active.id), id: active.id),
                          if (small != null && small.id != active.id)
                            _Corner(
                              corner: pip!.str('corner', 'br'),
                              onMoved: (c) => _direct({
                                'pip': {...pip, 'corner': c},
                              }),
                              child: LookPicture(key: ValueKey('s${small.id}'), id: small.id),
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
              childAspectRatio: 1.05,
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              children: [
                for (final c in sources)
                  _SourceTile(
                    source: c,
                    selected: c.id == active?.id,
                    onTap: () => unawaited(_tap(c, active?.id)),
                  ),
              ],
            ),
            YfCard.rows([
              YfSwitchRow(
                icon: Ph.pictureInPicture,
                title: 'Picture in picture',
                detail: on.length < 2
                    ? 'Start a second camera first'
                    : 'Drag the small one to another corner',
                value: small != null,
                onChanged: on.length < 2
                    ? null
                    : (x) => _direct({
                        'pip': x && spare != null
                            ? {'source': spare.id, 'corner': 'br', 'scale': 0.28}
                            : null,
                      }),
              ),
              YfSwitchRow(
                icon: Ph.waveform,
                title: 'Cut to whoever talks',
                detail: 'Follows the loudest microphone',
                value: v.yes('auto_cut'),
                onChanged: on.length < 2 ? null : (x) => _direct({'auto_cut': x}),
              ),
              YfSwitchRow(
                icon: Ph.gitMerge,
                title: 'Fade between cameras',
                value: v.yes('fade', or: true),
                onChanged: on.isEmpty ? null : (x) => _direct({'fade': x}),
              ),
            ]),
            YfQuietButton(
              icon: Ph.plus,
              label: 'Add another device',
              onTap: () => context.push('/devices'),
            ),
          ],
        );
      },
    );
  }
}

/// The small picture. It can be dragged into any corner.
class _Corner extends StatefulWidget {
  const _Corner({required this.corner, required this.onMoved, required this.child});

  final String corner;
  final ValueChanged<String> onMoved;
  final Widget child;

  @override
  State<_Corner> createState() => _CornerState();
}

class _CornerState extends State<_Corner> {
  Offset? _drag;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final size = Size(box.maxWidth * 0.28, box.maxHeight * 0.4);
      const gap = YfSpace.m;
      final home = Offset(
        widget.corner.endsWith('l') ? gap : box.maxWidth - size.width - gap,
        widget.corner.startsWith('t') ? gap : box.maxHeight - size.height - gap,
      );
      final at = _drag ?? home;
      return Stack(
        children: [
          AnimatedPositioned(
            duration: _drag == null ? const Duration(milliseconds: 180) : Duration.zero,
            curve: Curves.easeOut,
            left: at.dx,
            top: at.dy,
            width: size.width,
            height: size.height,
            child: GestureDetector(
              onPanStart: (_) => setState(() => _drag = home),
              onPanUpdate: (d) => setState(() => _drag = (_drag ?? home) + d.delta),
              onPanEnd: (_) {
                final mid = (_drag ?? home) + size.center(Offset.zero);
                final c =
                    '${mid.dy < box.maxHeight / 2 ? 't' : 'b'}'
                    '${mid.dx < box.maxWidth / 2 ? 'l' : 'r'}';
                setState(() => _drag = null);
                if (c != widget.corner) widget.onMoved(c);
              },
              child: DecoratedBox(
                position: DecorationPosition.foreground,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(YfRadii.chip),
                  border: Border.all(color: context.yf.bg, width: 2),
                ),
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(YfRadii.chip),
                  child: widget.child,
                ),
              ),
            ),
          ),
        ],
      );
    },
  );
}

class _SourceTile extends StatelessWidget {
  const _SourceTile({required this.source, required this.selected, required this.onTap});

  final CamSource source;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final ink = selected ? p.onAccent : p.ink;
    return YfPress(
      onTap: onTap,
      selected: selected,
      label: source.on ? 'Show ${source.name}' : 'Start ${source.name}',
      color: selected ? p.accent : p.surface,
      radius: YfRadii.card,
      haptic: true,
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.xs),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(YfRadii.chip),
                  child: SizedBox(
                    width: double.infinity,
                    child: source.on
                        ? LookPicture(id: source.id)
                        : ColoredBox(
                            color: p.raised,
                            child: Icon(source.icon, size: 30, color: p.inkSoft),
                          ),
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(YfSpace.s, YfSpace.s, YfSpace.s, YfSpace.xs),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      source.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: YfType.strong.copyWith(color: ink),
                    ),
                    Text(
                      source.on ? source.detail : 'Tap to start',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: YfType.small.copyWith(color: selected ? p.onAccent : p.inkSoft),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

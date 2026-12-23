import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/camera_parts.dart';
import 'package:yfph/ui/parts.dart';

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
                          SourcePicture(active.id),
                          if (small != null && small.id != active.id)
                            CornerPicture(
                              corner: pip!.str('corner', 'br'),
                              onMoved: (c) => _direct({
                                'pip': {...pip, 'corner': c},
                              }),
                              child: SourcePicture(small.id),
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
                  SourceTile(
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

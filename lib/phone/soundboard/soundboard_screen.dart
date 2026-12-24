import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/sound_parts.dart';

/// Sounds for the call and for yourself (`Soundboard.png`, always dark).
class SoundboardScreen extends ConsumerStatefulWidget {
  const SoundboardScreen({super.key});

  @override
  ConsumerState<SoundboardScreen> createState() => _SoundboardScreenState();
}

class _SoundboardScreenState extends ConsumerState<SoundboardScreen> {
  String _page = 'Stream';
  double? _sending;

  CoreApi get _core => ref.read(coreProvider);

  Future<void> _add() async {
    final ok = await addSound(context, _core, (d) {
      if (mounted) setState(() => _sending = d);
    });
    if (mounted && ok) setState(() => _page = 'Mine');
  }

  void _volume(String key, double v) => ref.setRole(RoleId.mic, {key: v / 100});

  @override
  Widget build(BuildContext context) {
    final news = ref.watch(topicProvider('sounds'));
    final reachable = ref.watch(reachableProvider) != null;
    final mic = ref.roleSettings(RoleId.mic);
    final live = ref.myRole(RoleId.mic).run == RoleRun.on;
    final pads = [
      for (final p in news?.maps('pads') ?? const <Map<String, Object?>>[])
        if (p['page'] == _page) p,
    ];
    final playing = {
      for (final p in news?.maps('playing') ?? const <Map<String, Object?>>[])
        p.str('id'): p.num0('at'),
    };

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        return YfPage(
          title: 'Soundboard',
          actions: [
            YfIconButton(
              icon: live ? Ph.microphone : Ph.microphoneSlash,
              label: 'Mic',
              onTap: () => context.push('/mic'),
            ),
          ],
          children: [
            YfChips<String>(
              scroll: true,
              value: _page,
              choices: [for (final c in soundPages) YfChoice(c, c)],
              onChanged: (c) => setState(() => _page = c),
            ),
            if (!reachable)
              const YfEmpty(
                icon: Ph.plugs,
                title: 'No computer connected',
                detail: 'The sounds play in the microphone of your computer. Connect it first.',
              )
            else if (news == null)
              const SizedBox(height: 240, child: Center(child: CircularProgressIndicator()))
            else ...[
              if (_page == 'Mine' && pads.isEmpty)
                const YfEmpty(
                  icon: Ph.musicNotesPlus,
                  title: 'Your own sounds',
                  detail: 'Add an MP3, WAV, OGG, M4A or FLAC from this phone. Up to 5 minutes.',
                ),
              LayoutBuilder(
                builder: (context, box) {
                  final columns = box.maxWidth < MediaQuery.textScalerOf(context).scale(290)
                      ? 2
                      : 3;
                  return GridView.count(
                    crossAxisCount: columns,
                    mainAxisSpacing: YfSpace.cards,
                    crossAxisSpacing: YfSpace.cards,
                    childAspectRatio: columns == 2 ? 1.25 : 0.98,
                    shrinkWrap: true,
                    physics: const NeverScrollableScrollPhysics(),
                    children: [
                      for (final pad in pads)
                        YfTile(
                          label: pad.str('label'),
                          icon: iconByName(pad.str('icon')),
                          color: swatchByName(pad.str('tone')).color,
                          onColor: swatchByName(pad.str('tone')).on,
                          selected: playing.containsKey(pad['id']),
                          progress: playing[pad['id']],
                          corner: pad.yes('loop') ? 'Loop' : null,
                          onTap: () => unawaited(
                            tryIt(context, () => _core.ask('sounds.tap', {'id': pad['id']})),
                          ),
                          onLongPress: () => unawaited(editSound(context, _core, pad)),
                        ),
                      YfTile(
                        label: _sending == null ? 'Add' : 'Adding…',
                        icon: Ph.plus,
                        color: p.surface,
                        onColor: p.ink,
                        progress: _sending,
                        onTap: _sending == null ? () => unawaited(_add()) : null,
                      ),
                    ],
                  );
                },
              ),
              Text(
                'Tap again to stop. Press and hold to change a sound.',
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            ],
            YfCard.rows([
              LiveSlider(
                icon: Ph.users,
                label: 'In call',
                labelWidth: 68,
                value: mic.num0('clip_call', 0.7) * 100,
                onMoving: (v) => _volume('clip_call', v),
                onChanged: (v) => _volume('clip_call', v),
              ),
              LiveSlider(
                icon: Ph.headphones,
                label: 'For me',
                labelWidth: 68,
                value: mic.num0('clip_me', 0.4) * 100,
                onMoving: (v) => _volume('clip_me', v),
                onChanged: (v) => _volume('clip_me', v),
              ),
              YfSwitchRow(
                icon: Ph.microphone,
                title: 'Lower my mic while a clip plays',
                value: mic.yes('duck', or: true),
                onChanged: (v) => ref.setRole(RoleId.mic, {'duck': v}),
              ),
            ]),
            if (reachable && !live)
              Text(
                'Your mic is off, so only you hear the sounds.',
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            YfQuietButton(
              icon: Ph.stop,
              label: 'Stop all sounds',
              danger: true,
              onTap: () => _core.hint('sounds.stop'),
            ),
          ],
        );
      },
    );
  }
}

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// Sounds for the call and for yourself (`Soundboard.png`, always dark).
class SoundboardScreen extends ConsumerStatefulWidget {
  const SoundboardScreen({super.key});

  @override
  ConsumerState<SoundboardScreen> createState() => _SoundboardScreenState();
}

const _pages = ['Stream', 'Meme', 'Music', 'Mine'];

class _SoundboardScreenState extends ConsumerState<SoundboardScreen> {
  String _page = 'Stream';
  double? _sending;

  CoreApi get _core => ref.read(coreProvider);

  Future<void> _add() async {
    final file = await pickFile(kinds: const ['mp3', 'wav', 'ogg', 'm4a', 'aac', 'flac']);
    if (file == null || !mounted) return;
    setState(() => _sending = 0);
    final name = file.name.replaceFirst(RegExp(r'\.[^.]*$'), '');
    await tryIt(context, () async {
      final id = await sendFile(
        _core,
        file.bytes,
        onDone: (d) {
          if (mounted) setState(() => _sending = d);
        },
      );
      await _core.ask(
        'sounds.put',
        {
          'upload': id,
          'name': file.name,
          'pad': {
            'id': 'mine_${DateTime.now().millisecondsSinceEpoch}',
            'label': name.length > 18 ? name.substring(0, 18).trim() : name,
            'icon': 'musicNote',
            'page': 'Mine',
            'tone': YfSwatch.values[DateTime.now().second % YfSwatch.values.length].name,
          },
        },
        '',
        const Duration(seconds: 40),
      );
      if (mounted) setState(() => _page = 'Mine');
    });
    if (mounted) setState(() => _sending = null);
  }

  Future<void> _edit(Map<String, Object?> pad) => showYfSheet<void>(
    context,
    builder: (_) => EditPad(pad: pad, core: _core),
  );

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
              choices: [for (final c in _pages) YfChoice(c, c)],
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
                          onLongPress: () => unawaited(_edit(pad)),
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

/// Changes the name, colour, volume and keys of one sound. Also used on the computer.
class EditPad extends StatefulWidget {
  const EditPad({super.key, required this.pad, required this.core});

  final Map<String, Object?> pad;
  final CoreApi core;

  @override
  State<EditPad> createState() => _EditPadState();
}

class _EditPadState extends State<EditPad> {
  late var _pad = Map.of(widget.pad);
  late final _name = TextEditingController(text: widget.pad.str('label'));

  bool get _own => widget.pad['file'] != null;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _set(String k, Object? v) => setState(() => _pad = {..._pad, k: v});

  Future<void> _done(String topic, Map<String, Object?> v) async {
    if (await tryIt(context, () => widget.core.ask(topic, v)) && mounted) {
      Navigator.of(context).pop();
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.l,
      children: [
        Text('Change sound', style: YfType.heading.copyWith(color: p.ink)),
        TextField(
          controller: _name,
          maxLength: 18,
          decoration: const InputDecoration(labelText: 'Name', counterText: ''),
          onTapOutside: (_) => FocusScope.of(context).unfocus(),
        ),
        SwatchPicker(value: _pad.str('tone'), onChanged: (c) => _set('tone', c)),
        LiveSlider(
          label: 'Volume',
          icon: Ph.speakerHigh,
          max: 200,
          value: _pad.num0('volume', 1) * 100,
          onChanged: (v) => _set('volume', v / 100),
        ),
        YfSwitchRow(
          icon: Ph.repeat,
          title: 'Play again and again',
          value: _pad.yes('loop'),
          onChanged: (v) => _set('loop', v),
        ),
        YfPrimaryButton(
          label: 'Save',
          onTap: () => unawaited(
            _done('sounds.put', {
              'pad': {..._pad, if (_name.text.trim().isNotEmpty) 'label': _name.text.trim()},
            }),
          ),
        ),
        YfQuietButton(
          icon: Ph.trash,
          label: _own ? 'Delete this sound' : 'Take it off the board',
          danger: true,
          onTap: () => unawaited(_done('sounds.drop', {'id': _pad['id']})),
        ),
      ],
    );
  }
}

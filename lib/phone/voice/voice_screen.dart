import 'dart:async';
import 'dart:io';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/core/voices.dart';
import 'package:yfph/ui/brought.dart';
import 'package:yfph/ui/parts.dart';

/// Voice changer (`Voice.png`, always dark).
class VoiceScreen extends ConsumerStatefulWidget {
  const VoiceScreen({super.key});

  @override
  ConsumerState<VoiceScreen> createState() => _VoiceScreenState();
}

class _VoiceScreenState extends ConsumerState<VoiceScreen> {
  /// What "Hear it first" is doing: null, `record` or `play`.
  String? _trying;
  StreamSubscription<ToldEvent>? _sub;
  final _parts = FileParts();

  Voice get _now => {...plainVoice, ...?_as(ref.roleSettings(RoleId.mic)['voice_fx'])};

  static Voice? _as(Object? v) =>
      v is Map ? {for (final e in v.entries) '${e.key}': e.value} : null;

  List<Voice> get _mine => [
    if (ref.kept<Object?>('voices.mine', null) case final List<Object?> l) ...l.map(_as).nonNulls,
  ];

  @override
  void initState() {
    super.initState();
    _sub = ref.read(coreProvider).told('voice').listen(_heard);
  }

  @override
  void dispose() {
    unawaited(_sub?.cancel());
    super.dispose();
  }

  void _use(Voice v) => ref.setRole(RoleId.mic, {'voice_fx': v});

  /// A changed built-in voice keeps its name and picture until it is saved as an own one.
  void _tweak(String key, double v) => _use({..._now, key: v});

  Future<void> _try() async {
    final core = ref.read(coreProvider);
    if (_trying != null) return;
    setState(() => _trying = 'record');
    final ok = await tryIt(
      context,
      () => core.ask('voice.try', {'voice': _now}, '', const Duration(seconds: 15)),
    );
    if (mounted && (!ok || _trying == 'record')) setState(() => _trying = null);
  }

  Future<void> _heard(ToldEvent e) async {
    if (e.v['now'] case final String now) {
      if (mounted) setState(() => _trying = now);
      return;
    }
    final wav = _parts.add(e.v);
    if (wav == null) return;
    final f = File('${(await getTemporaryDirectory()).path}/voice_try.wav');
    await f.writeAsBytes(wav);
    await PhoneSystem.instance.call<void>('play', {'path': f.path});
    if (mounted) setState(() => _trying = null);
  }

  Future<void> _save() async {
    final mine = _mine;
    if (mine.length >= 30) {
      say(context, 'You have 30 voices. Remove one first.');
      return;
    }
    final name = await askText(
      context,
      title: 'Name your voice',
      yes: 'Save',
      start: 'My ${_now.str('name').toLowerCase()}',
      max: 16,
    );
    if (name == null || !mounted) return;
    final v = {
      ..._now,
      'id': 'mine_${DateTime.now().millisecondsSinceEpoch}',
      'name': name,
      'subtitle': 'Your own mix',
      'icon': 'sparkle',
    };
    ref.keep('voices.mine', [...mine, v]);
    _use(v);
  }

  Future<void> _remove(Voice v) async {
    final yes = await ask(
      context,
      title: 'Remove ${v.str('name')}?',
      detail: 'You can make it again with the sliders.',
      yes: 'Remove',
      danger: true,
    );
    if (!yes || !mounted) return;
    ref.keep('voices.mine', [
      for (final m in _mine)
        if (m['id'] != v['id']) m,
    ]);
    if (_now['id'] == v['id']) _use(plainVoice);
  }

  @override
  Widget build(BuildContext context) {
    final run = ref.myRole(RoleId.mic).run;
    final micOn = run == RoleRun.on || run == RoleRun.starting;
    final now = _now;
    final plain = now['id'] == 'me' && plainVoice.entries.every((e) => now[e.key] == e.value);
    final all = [...ref.watch(allVoicesProvider), ..._mine];

    Widget part(String label, String key) => LiveSlider(
      label: label,
      labelWidth: 68,
      value: now.num0(key) * 100,
      onMoving: (v) => _tweak(key, v / 100),
      onChanged: (v) => _tweak(key, v / 100),
    );

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        return YfPage(
          title: 'Voice changer',
          actions: [if (micOn && !plain) const YfLive('On') else const YfPill('Off')],
          children: [
            YfCard(
              progress: plain ? 0.04 : 0.66,
              active: micOn && !plain,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.s,
                children: [
                  Text(now.str('name'), style: YfType.display.copyWith(color: p.ink)),
                  Text(now.str('subtitle'), style: YfType.caption.copyWith(color: p.inkSoft)),
                  const SizedBox(height: YfSpace.xs),
                  if (micOn)
                    const LevelBars(role: RoleId.mic, height: 42)
                  else
                    YfQuietButton(
                      label: 'Turn the mic on',
                      icon: Ph.microphone,
                      onTap: () => unawaited(ref.startRole(context, RoleId.mic)),
                    ),
                ],
              ),
            ),
            GridView.count(
              crossAxisCount: 3,
              mainAxisSpacing: YfSpace.cards,
              crossAxisSpacing: YfSpace.cards,
              childAspectRatio: 1.15,
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              children: [
                for (final v in all)
                  _VoiceTile(
                    voice: v,
                    selected: v['id'] == now['id'],
                    onTap: () => _use(v),
                    onLongPress: '${v['id']}'.startsWith('mine_')
                        ? () => unawaited(_remove(v))
                        : null,
                  ),
              ],
            ),
            if (_mine.isNotEmpty)
              Text(
                'Press and hold one of your own voices to remove it.',
                style: YfType.caption.copyWith(color: p.inkSoft),
              ),
            YfCard.rows([
              LiveSlider(
                label: 'Pitch',
                value: now.num0('pitch'),
                min: -12,
                max: 12,
                unit: '',
                labelWidth: 68,
                onMoving: (v) => _tweak('pitch', v.roundToDouble()),
                onChanged: (v) => _tweak('pitch', v.roundToDouble()),
              ),
              part('Size', 'size'),
              part('Echo', 'echo'),
              part('Grit', 'grit'),
            ]),
            PairRow([
              YfQuietButton(
                icon: Ph.ear,
                label: switch (_trying) {
                  'record' => 'Speak now…',
                  'play' => 'Playing…',
                  _ => 'Hear it first',
                },
                onPage: true,
                onTap: micOn && _trying == null ? () => unawaited(_try()) : null,
              ),
              YfQuietButton(
                icon: Ph.plus,
                label: 'Save as mine',
                onPage: true,
                onTap: () => unawaited(_save()),
              ),
            ]),
            Text(
              "Works in games, calls and recordings. It can't copy a real person's voice.",
              style: YfType.caption.copyWith(color: p.inkSoft),
            ),
          ],
        );
      },
    );
  }
}

class _VoiceTile extends StatelessWidget {
  const _VoiceTile({
    required this.voice,
    required this.selected,
    required this.onTap,
    this.onLongPress,
  });

  final Voice voice;
  final bool selected;
  final VoidCallback onTap;
  final VoidCallback? onLongPress;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final ink = selected ? p.onAccent : p.ink;
    return YfPress(
      onTap: onTap,
      onLongPress: onLongPress,
      selected: selected,
      label: '${voice.str('name')} voice',
      color: selected ? p.accent : p.surface,
      radius: YfRadii.card,
      haptic: true,
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.s),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            spacing: YfSpace.xs,
            children: [
              Icon(iconByName(voice.str('icon')), size: 26, color: ink),
              Text(
                voice.str('name'),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: YfType.strong.copyWith(color: ink),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

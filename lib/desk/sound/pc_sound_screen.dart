import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/core/voices.dart';
import 'package:yfph/desk/sound/fader.dart';
import 'package:yfph/ui/brought.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/sound_parts.dart';

const _live = {RoleRun.on, RoleRun.starting, RoleRun.paused};

/// The mixer, the microphone, the voice changer and the soundboard (`PCSound.png`).
class PcSoundScreen extends ConsumerStatefulWidget {
  const PcSoundScreen({super.key});

  @override
  ConsumerState<PcSoundScreen> createState() => _PcSoundScreenState();
}

class _PcSoundScreenState extends ConsumerState<PcSoundScreen> {
  String? _chosen;
  String _page = 'Stream';
  double? _sending;

  CoreApi get _core => ref.read(coreProvider);

  void _change(String phone, Map<String, Object?> patch) =>
      unawaited(_core.run(ChangeRole(phone, RoleId.mic, patch)).catchError((Object _) {}));

  @override
  Widget build(BuildContext context) {
    final s = ref.live;
    final phones = [
      for (final d in s.devices)
        if (d.kind.isPhone && d.link == LinkStatus.connected) d,
    ];
    bool has(Device d, RoleId r) => _live.contains(s.roles[d.id]?[r]?.run);
    final phone =
        phones.where((d) => d.id == _chosen).firstOrNull ??
        phones.where((d) => has(d, RoleId.mic)).firstOrNull ??
        phones.where((d) => d.active).firstOrNull ??
        phones.firstOrNull;
    final setup = s.setup.where((x) => x.id == 'mic').firstOrNull;
    final mic = s.roles[phone?.id]?[RoleId.mic];
    final hears = phone != null && has(phone, RoleId.pcSound);

    final narrow = MediaQuery.sizeOf(context).width < 640;
    final send = phone == null
        ? null
        : InlineButton(
            label: hears ? 'Stop sending to ${phone.name}' : 'Send PC sound to ${phone.name}',
            icon: Ph.headphones,
            onPage: true,
            onTap: () => unawaited(
              tryIt(
                context,
                () => _core.run(
                  hears
                      ? StopRole(phone.id, RoleId.pcSound)
                      : StartRole(phone.id, RoleId.pcSound, const {'mute_pc': true}),
                ),
              ),
            ),
          );
    return YfPage(
      title: 'Sound',
      back: false,
      maxWidth: 1120,
      actions: [if (phone != null && !narrow) send!],
      children: [
        if (phone != null && narrow) send!,
        if (setup != null && setup.state != SetupState.ok)
          YfCard(
            child: YfRow(
              icon: Ph.microphone,
              title: setup.title,
              detail: setup.why,
              trailing: InlineButton(
                label: 'Set up',
                primary: true,
                onTap: () => unawaited(tryIt(context, () => _core.run(const RunSetup('mic')))),
              ),
            ),
          ),
        if (mic?.problem case final problem?) SetupCard(failure: problem, setup: 'mic'),
        _Mixer(phone: phone, mic: mic),
        if (phones.length > 1)
          YfChips<String>(
            choices: [for (final d in phones) YfChoice(d.id, d.name, icon: Ph.deviceMobile)],
            value: phone?.id ?? '',
            onChanged: (v) => setState(() => _chosen = v),
          ),
        LayoutBuilder(
          builder: (context, box) {
            final cards = [
              if (phone == null)
                const YfCard(
                  child: YfRow(
                    icon: Ph.microphone,
                    title: 'yfph Mic',
                    detail: 'Connect a phone to use it as a microphone.',
                  ),
                )
              else ...[
                _mic(context, phone, mic, setup),
                _voice(context, phone, mic),
              ],
              _board(context),
            ];
            if (box.maxWidth < 760) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.cards,
                children: cards,
              );
            }
            return Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.cards,
              children: [for (final c in cards) Expanded(child: c)],
            );
          },
        ),
        PlayingCard(name: s.me.name),
      ],
    );
  }

  Widget _mic(BuildContext context, Device phone, RoleStatus? now, SetupItem? setup) {
    final p = context.yf;
    final on = _live.contains(now?.run);
    final set = now?.settings ?? const <String, Object?>{};
    final muted = set.yes('muted');
    Widget flip(IconData icon, String title, String key) => YfSwitchRow(
      icon: icon,
      title: title,
      value: set.yes(key, or: true),
      onChanged: (v) => _change(phone.id, {key: v}),
    );
    Widget tone(String label, String key) => LiveSlider(
      label: label,
      labelWidth: 60,
      value: (set.num0(key) + 1) * 50,
      onMoving: (v) => _change(phone.id, {key: v / 50 - 1}),
      onChanged: (v) => _change(phone.id, {key: v / 50 - 1}),
    );
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Row(
            spacing: YfSpace.s,
            children: [
              Expanded(
                child: Text('yfph Mic', style: YfType.title.copyWith(color: p.ink)),
              ),
              if (on && !muted)
                YfLive(now?.usedBy == null ? 'Live' : 'In ${now!.usedBy}')
              else
                YfPill(on ? 'Muted' : 'Off'),
            ],
          ),
          if (!on)
            YfPrimaryButton(
              label: 'Turn the mic on',
              icon: Ph.microphone,
              onTap: () => unawaited(
                tryIt(context, () => _core.run(StartRole(phone.id, RoleId.mic, const {}))),
              ),
            )
          else ...[
            LevelBars(role: RoleId.mic, silent: muted, height: 50),
            flip(Ph.speakerSimpleSlash, 'Remove noise', 'denoise'),
            flip(Ph.arrowsInLineHorizontal, 'Remove echo', 'echo'),
            flip(Ph.waves, 'Steady volume', 'steady'),
            tone('Bass', 'bass'),
            tone('Voice', 'voice'),
            tone('Bright', 'bright'),
            PairRow([
              YfQuietButton(
                label: muted ? 'Unmute' : 'Mute',
                icon: muted ? Ph.microphone : Ph.microphoneSlash,
                onTap: () => _change(phone.id, {'muted': !muted}),
              ),
              YfQuietButton(
                label: 'Turn off',
                icon: Ph.power,
                danger: true,
                onTap: () =>
                    unawaited(tryIt(context, () => _core.run(StopRole(phone.id, RoleId.mic)))),
              ),
            ]),
          ],
          if (setup?.state == SetupState.ok) ...[
            Text(setup!.why, style: YfType.caption.copyWith(color: p.inkSoft)),
            YfQuietButton(
              label: 'Test in your browser',
              icon: Ph.play,
              onTap: () => unawaited(tryIt(context, () => _core.run(const TestSetup('mic')))),
            ),
          ],
        ],
      ),
    );
  }

  Widget _voice(BuildContext context, Device phone, RoleStatus? mic) {
    final p = context.yf;
    final now = <String, Object?>{
      ...plainVoice,
      if (mic?.settings['voice_fx'] case final Map<Object?, Object?> m)
        for (final e in m.entries) '${e.key}': e.value,
    };
    final all = ref.watch(allVoicesProvider);
    final on = _live.contains(mic?.run);
    void use(Voice v) => _change(phone.id, {'voice_fx': v});
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Voice changer', style: YfType.title.copyWith(color: p.ink)),
          if (!on)
            Text(
              'Turn the mic on to change your voice.',
              style: YfType.body.copyWith(color: p.inkSoft),
            )
          else ...[
            YfChips<String>(
              inCard: true,
              choices: [
                for (final v in all) YfChoice(v.str('id'), v.str('name')),
                // One that was made on the phone.
                if (!all.any((v) => v['id'] == now['id']))
                  YfChoice(now.str('id'), now.str('name', 'Yours')),
              ],
              value: now.str('id'),
              onChanged: (id) => use(all.firstWhere((v) => v['id'] == id, orElse: () => now)),
            ),
            LiveSlider(
              label: 'Pitch',
              labelWidth: 60,
              min: -12,
              max: 12,
              unit: '',
              value: now.num0('pitch').toDouble(),
              onMoving: (v) => use({...now, 'pitch': v.roundToDouble()}),
              onChanged: (v) => use({...now, 'pitch': v.roundToDouble()}),
            ),
            for (final (label, key) in const [('Size', 'size'), ('Echo', 'echo'), ('Grit', 'grit')])
              LiveSlider(
                label: label,
                labelWidth: 60,
                value: now.num0(key) * 100,
                onMoving: (v) => use({...now, key: v / 100}),
                onChanged: (v) => use({...now, key: v / 100}),
              ),
          ],
        ],
      ),
    );
  }

  Widget _board(BuildContext context) {
    final p = context.yf;
    final news = ref.watch(topicProvider('sounds'));
    final playing = {
      for (final x in news?.maps('playing') ?? const <Map<String, Object?>>[]) x.str('id'),
    };
    final pads = [
      for (final x in news?.maps('pads') ?? const <Map<String, Object?>>[])
        if (x['page'] == _page) x,
    ];
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Soundboard', style: YfType.title.copyWith(color: p.ink)),
          YfChips<String>(
            inCard: true,
            choices: [for (final c in soundPages) YfChoice(c, c)],
            value: _page,
            onChanged: (c) => setState(() => _page = c),
          ),
          LayoutBuilder(
            builder: (context, box) {
              final columns = box.maxWidth < 250 ? 2 : 3;
              final w = (box.maxWidth - YfSpace.s * (columns - 1)) / columns;
              Widget pad(
                String label, {
                bool on = false,
                VoidCallback? onTap,
                VoidCallback? change,
              }) => SizedBox(
                width: w,
                height: 58,
                child: GestureDetector(
                  onSecondaryTap: change,
                  child: YfPress(
                    onTap: onTap,
                    onLongPress: change,
                    selected: on,
                    label: label,
                    radius: YfRadii.chip,
                    color: on ? p.accent : p.raised,
                    child: Center(
                      child: Padding(
                        padding: const EdgeInsets.symmetric(horizontal: YfSpace.xs),
                        child: Text(
                          label,
                          textAlign: TextAlign.center,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          textScaler: MediaQuery.textScalerOf(context).clamp(maxScaleFactor: 1.2),
                          style: YfType.small.copyWith(color: on ? p.onAccent : p.ink),
                        ),
                      ),
                    ),
                  ),
                ),
              );
              return Wrap(
                spacing: YfSpace.s,
                runSpacing: YfSpace.s,
                children: [
                  for (final x in pads)
                    pad(
                      x.str('label'),
                      on: playing.contains(x['id']),
                      onTap: () =>
                          unawaited(tryIt(context, () => _core.ask('sounds.tap', {'id': x['id']}))),
                      change: () => unawaited(editSound(context, _core, x)),
                    ),
                  pad(
                    _sending == null ? 'Add' : '${(_sending! * 100).round()}%',
                    onTap: _sending == null
                        ? () async {
                            final ok = await addSound(context, _core, (d) {
                              if (mounted) setState(() => _sending = d);
                            });
                            if (mounted && ok) setState(() => _page = 'Mine');
                          }
                        : null,
                  ),
                ],
              );
            },
          ),
          Text(
            'Click again to stop. Right-click a sound to change it or give it keys.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
          if (playing.isNotEmpty)
            YfQuietButton(
              label: 'Stop all sounds',
              icon: Ph.stop,
              danger: true,
              onTap: () => _core.hint('sounds.stop'),
            ),
        ],
      ),
    );
  }
}

/// Everything, the mic, each app and the soundboard, side by side.
class _Mixer extends ConsumerWidget {
  const _Mixer({required this.phone, required this.mic});

  final Device? phone;
  final RoleStatus? mic;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final v = ref.watch(topicProvider('mixer'));
    final apps = v?.maps('apps') ?? const <Map<String, Object?>>[];
    final on = _live.contains(mic?.run);
    void set(String key, double x) =>
        unawaited(core.run(ChangeRole(phone!.id, RoleId.mic, {key: x})).catchError((Object _) {}));
    final faders = [
      Fader(
        icon: v?.yes('muted') ?? false ? Ph.speakerSlash : Ph.speakerHigh,
        label: 'Everything',
        value: v?.num0('volume').toDouble() ?? ref.live.computer?.volume ?? 0,
        onChanged: (x) => core.hint('mixer.all', {'volume': x}),
      ),
      if (on)
        Fader(
          icon: Ph.microphone,
          label: 'yfph Mic',
          value: (mic?.settings ?? const {}).num0('level', 1).toDouble(),
          onChanged: (x) => set('level', x),
        ),
      for (final a in apps)
        Fader(
          key: ValueKey(a['id']),
          icon: iconForApp(a.str('name')),
          label: a.str('name'),
          value: a.yes('muted') ? 0 : a.num0('volume').toDouble(),
          onChanged: (x) =>
              core.hint('mixer.app', {'id': a['id'], 'volume': x, 'muted': x < 0.005}),
        ),
      if (on)
        Fader(
          icon: Ph.megaphone,
          label: 'Soundboard',
          value: (mic?.settings ?? const {}).num0('clip_call', 0.7).toDouble(),
          onChanged: (x) => set('clip_call', x),
        ),
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        LayoutBuilder(
          builder: (context, box) {
            const least = 104.0;
            final fit = (box.maxWidth / (least + YfSpace.cards)).floor().clamp(1, 7);
            final w = (box.maxWidth - YfSpace.cards * (fit - 1)) / fit;
            return Wrap(
              spacing: YfSpace.cards,
              runSpacing: YfSpace.cards,
              children: [
                // A few are not stretched over the whole window.
                for (final f in faders) SizedBox(width: w.clamp(0, 150).toDouble(), child: f),
              ],
            );
          },
        ),
        if (v != null && apps.isEmpty)
          Text(
            v.str('why', 'Apps that play sound show up here.'),
            style: YfType.caption.copyWith(color: context.yf.inkSoft),
          ),
      ],
    );
  }
}

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/tv/arrows.dart';
import 'package:yfph/phone/tv/on_tv.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/tv_parts.dart';

/// A remote for the TV, streaming stick or projector at home (`TV.png`, always dark).
class TvScreen extends ConsumerStatefulWidget {
  const TvScreen({super.key});

  @override
  ConsumerState<TvScreen> createState() => _TvScreenState();
}

class _TvScreenState extends ConsumerState<TvScreen> {
  CoreApi get _core => ref.read(coreProvider);

  /// Keys are sent one by one, and only the first of many failures is shown.
  bool _failing = false;

  Future<void> _key(String k) async {
    try {
      await _core.ask('tv.key', {'k': k});
      _failing = false;
    } on AppFailure catch (f) {
      if (!_failing && mounted) say(context, f.message);
      _failing = true;
    }
  }

  void _list() => unawaited(
    showYfSheet<void>(
      context,
      builder: (context) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Your TVs', style: YfType.heading.copyWith(color: context.yf.ink)),
          TvList(onChosen: () => Navigator.of(context).pop()),
        ],
      ),
    ),
  );

  @override
  Widget build(BuildContext context) => DarkPage(builder: _page);

  Widget _page(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider);
    final v = ref.watch(topicProvider('tv'));
    final all = v?.maps('tvs') ?? const [];
    final at = all.where((t) => t.str('id') == v!.str('at')).firstOrNull;
    if (pc == null || v == null || at == null) {
      return YfPage(
        title: 'TV remote',
        children: [
          if (pc == null)
            const YfEmpty(
              icon: Ph.television,
              title: 'Your computer finds the TV',
              detail: 'It is not connected right now. The remote works as soon as it is back.',
            )
          else ...[
            Text(
              'Choose the TV, streaming stick or projector that this phone should control.',
              style: YfType.body.copyWith(color: p.inkSoft),
            ),
            const TvList(),
            if (ref.live.me.kind == DeviceKind.android)
              YfCard.rows([
                YfRow(
                  icon: Ph.bluetooth,
                  title: 'It is not in the list?',
                  detail: 'Fire TV, Apple TV and others take this phone as a Bluetooth keyboard',
                  onTap: () => context.push('/bluetooth'),
                ),
              ]),
          ],
        ],
      );
    }

    final on = v.str('state') == 'on';
    final press = on && v.yes('can_press');
    return YfPage(
      title: at.str('name'),
      actions: [
        if (v.yes('can_press') || !on)
          YfIconButton(
            icon: Ph.power,
            label: on ? 'Turn it off' : 'Turn it on',
            filled: true,
            color: p.warnSoft,
            iconColor: p.warn,
            onTap: () => unawaited(_key('power')),
          ),
      ],
      children: [
        Row(
          spacing: YfSpace.s,
          children: [
            Expanded(
              child: YfChips(
                scroll: true,
                choices: [
                  for (final t in all)
                    if (t.yes('known') || t.str('id') == at.str('id'))
                      YfChoice(t.str('id'), t.str('name')),
                ],
                value: at.str('id'),
                onChanged: (id) {
                  final to = all.firstWhere((t) => t.str('id') == id);
                  if (id != at.str('id')) unawaited(useTv(context, ref, to));
                },
              ),
            ),
            YfIconButton(icon: Ph.plus, label: 'Your TVs', onTap: _list),
          ],
        ),
        if (!on) TvDoor(tv: v),
        if (press) ...[
          Row(
            mainAxisAlignment: MainAxisAlignment.spaceBetween,
            children: [
              _Round(icon: Ph.arrowUUpLeft, label: 'Back', onTap: () => unawaited(_key('back'))),
              _Round(icon: Ph.house, label: 'Home', onTap: () => unawaited(_key('home'))),
              _Round(
                icon: Ph.microphone,
                label: 'Speak to the TV',
                onTap: () => unawaited(speakToTv(context, ref)),
              ),
              _Round(
                icon: Ph.keyboard,
                label: 'Type on the TV',
                onTap: () => unawaited(typeOnTv(context, _core)),
              ),
            ],
          ),
          Center(child: TvArrows(onKey: (k) => unawaited(_key(k)))),
        ],
        if (on) ...[
          _Sound(tv: v, onKey: (k) => unawaited(_key(k))),
          if (v.maps('apps').isNotEmpty) _Apps(tv: v),
          if (v.yes('can_show')) const PutOnTv(),
        ],
      ],
    );
  }
}

class _Round extends StatelessWidget {
  const _Round({required this.icon, required this.label, required this.onTap});

  static const _size = 60.0;

  final IconData icon;
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => YfPress(
    onTap: onTap,
    label: label,
    radius: _size / 2,
    color: context.yf.surface,
    haptic: true,
    child: SizedBox.square(
      dimension: _size,
      child: Icon(icon, size: 26, color: context.yf.ink),
    ),
  );
}

/// How loud it is, and what plays.
class _Sound extends ConsumerWidget {
  const _Sound({required this.tv, required this.onKey});

  static const _play = 54.0;

  final Map<String, Object?> tv;
  final ValueChanged<String> onKey;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    final press = tv.yes('can_press');
    final shown = tv.inner('showing');
    final film = shown?.str('what') == 'film';
    final muted = tv.yes('muted');
    void play(bool on) => unawaited(tryIt(context, () => core.ask('tv.play', {'on': on})));
    void jump(double secs) => unawaited(tryIt(context, () => core.ask('tv.jump', {'secs': secs})));

    Widget small(IconData icon, String label, VoidCallback onTap) =>
        YfIconButton(icon: icon, label: label, onTap: onTap);

    final mute = YfIconButton(
      icon: muted ? Ph.speakerSlash : Ph.speakerHigh,
      label: muted ? 'Sound on' : 'Sound off',
      iconColor: muted ? p.warn : p.inkSoft,
      onTap: press ? () => onKey('mute') : null,
    );
    return YfCard(
      child: Column(
        spacing: YfSpace.m,
        children: [
          if (tv.yes('exact'))
            Row(
              children: [
                if (press) mute,
                Expanded(
                  child: LiveSlider(
                    label: 'Volume',
                    labelWidth: 72,
                    value: tv.num0('volume') * 100,
                    onChanged: (x) =>
                        unawaited(tryIt(context, () => core.ask('tv.volume', {'v': x / 100}))),
                  ),
                ),
              ],
            )
          else if (press)
            Row(
              children: [
                mute,
                Expanded(
                  child: Text('Volume', style: YfType.strong.copyWith(color: p.ink)),
                ),
                small(Ph.minus, 'Quieter', () => onKey('volume_down')),
                small(Ph.plus, 'Louder', () => onKey('volume_up')),
              ],
            ),
          if (press || film)
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                if (press) small(PhFill.skipBack, 'The one before', () => onKey('previous')),
                small(
                  PhFill.rewind,
                  film ? '10 seconds back' : 'Rewind',
                  () => film ? jump(-10) : onKey('rewind'),
                ),
                YfPress(
                  label: film && !shown!.yes('plays') ? 'Play' : 'Play or pause',
                  radius: _play / 2,
                  color: p.accent,
                  haptic: true,
                  onTap: () => film ? play(!shown!.yes('plays')) : onKey('play'),
                  child: SizedBox.square(
                    dimension: _play,
                    child: Icon(
                      film
                          ? shown!.yes('plays')
                                ? PhFill.pause
                                : PhFill.play
                          : PhFill.playPause,
                      color: p.onAccent,
                      size: 26,
                    ),
                  ),
                ),
                small(
                  PhFill.fastForward,
                  film ? '10 seconds on' : 'Fast forward',
                  () => film ? jump(10) : onKey('forward'),
                ),
                if (press) small(PhFill.skipForward, 'The next one', () => onKey('next')),
              ],
            ),
        ],
      ),
    );
  }
}

/// The apps on the TV. Four are on the page, all of them one tap away.
class _Apps extends ConsumerWidget {
  const _Apps({required this.tv});

  final Map<String, Object?> tv;

  static const _colors = [
    YfSwatch.brick,
    YfSwatch.mist,
    YfSwatch.pine,
    YfSwatch.sun,
    YfSwatch.plum,
    YfSwatch.apricot,
  ];

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final apps = tv.maps('apps');
    final first = tv.strings('first');
    final shown = [
      for (final id in first) ...apps.where((a) => a.str('id') == id),
      for (final a in apps)
        if (!first.contains(a.str('id'))) a,
    ].take(4).toList();
    final core = ref.read(coreProvider);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        YfSection(
          'Apps',
          trailing: apps.length > 4
              ? InlineButton(
                  label: 'All',
                  onPage: true,
                  onTap: () =>
                      unawaited(showYfSheet<void>(context, builder: (_) => const _AllApps())),
                )
              : null,
        ),
        LayoutBuilder(
          builder: (context, box) {
            // Two in a row when the letters are large.
            final wide = box.maxWidth / MediaQuery.textScalerOf(context).scale(1) >= 300;
            final n = wide ? 4 : 2;
            final w = (box.maxWidth - (n - 1) * YfSpace.s) / n;
            return Wrap(
              spacing: YfSpace.s,
              runSpacing: YfSpace.s,
              children: [
                for (final a in shown)
                  SizedBox(
                    width: w,
                    child: YfPress(
                      haptic: true,
                      radius: YfRadii.primary,
                      color: _colors[apps.indexOf(a) % _colors.length].color,
                      onTap: () => unawaited(
                        tryIt(context, () => core.ask('tv.launch', {'id': a.str('id')})),
                      ),
                      child: ConstrainedBox(
                        constraints: const BoxConstraints(minHeight: 64),
                        child: Padding(
                          padding: const EdgeInsets.all(YfSpace.s),
                          child: Center(
                            child: Text(
                              a.str('name'),
                              maxLines: 2,
                              overflow: TextOverflow.ellipsis,
                              textAlign: TextAlign.center,
                              style: YfType.caption.copyWith(
                                color: _colors[apps.indexOf(a) % _colors.length].on,
                              ),
                            ),
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            );
          },
        ),
      ],
    );
  }
}

class _AllApps extends ConsumerWidget {
  const _AllApps();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final tv = ref.watch(topicProvider('tv')) ?? const <String, Object?>{};
    final first = tv.strings('first');
    final core = ref.read(coreProvider);
    void pin(String id) {
      final now = first.contains(id)
          ? [...first.where((f) => f != id)]
          : [...first.skip(first.length >= 4 ? 1 : 0), id];
      ref.read(topicProvider('tv').notifier).show({'first': now});
      unawaited(tryIt(context, () => core.ask('tv.first', {'apps': now})));
    }

    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.s,
      children: [
        Text('Apps on the TV', style: YfType.heading.copyWith(color: p.ink)),
        Text(
          'Tap one to open it. The pin keeps it on the remote.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
        for (final a in tv.maps('apps'))
          YfRow(
            icon: Ph.squaresFour,
            title: a.str('name'),
            trailing: YfIconButton(
              icon: first.contains(a.str('id')) ? PhFill.pushPin : Ph.pushPin,
              label: first.contains(a.str('id'))
                  ? 'Take ${a.str('name')} off the remote'
                  : 'Keep ${a.str('name')} on the remote',
              iconColor: first.contains(a.str('id')) ? p.accentText : p.inkSoft,
              onTap: () => pin(a.str('id')),
            ),
            onTap: () {
              Navigator.of(context).pop();
              unawaited(tryIt(context, () => core.ask('tv.launch', {'id': a.str('id')})));
            },
          ),
      ],
    );
  }
}

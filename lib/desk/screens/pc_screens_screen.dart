import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/desk/on_phone.dart';
import 'package:yfph/ui/class_code.dart';
import 'package:yfph/ui/desk_map.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';
import 'package:yfph/ui/tv_parts.dart';
import 'package:yfph/ui/wall_parts.dart';

const _live = {RoleRun.on, RoleRun.starting, RoleRun.paused};

/// All screens of this desk, also phones and tablets (`PCScreens.png`).
class PcScreensScreen extends ConsumerWidget {
  const PcScreensScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.live;
    // An extra screen comes and goes with its phone.
    ref.listen(
      stateProvider.select(
        (s) => {
          for (final e in (s.value ?? core.now).roles.entries) (e.key, e.value[RoleId.screen]?.run),
        }.toString(),
      ),
      (_, _) => ref.invalidate(pcScreensProvider),
    );
    final phones = [
      for (final d in state.devices)
        if (d.kind.isPhone && d.link == LinkStatus.connected) d,
    ];
    final roles = {
      for (final d in phones)
        if (state.roles[d.id]?[RoleId.screen] case final r? when _live.contains(r.run)) d: r,
    };
    final all = ref.watch(pcScreensProvider);
    final asks = all.value?.asks ?? false;
    final idle = phones.where((d) => !roles.containsKey(d)).toList();

    final cards = <Widget>[
      for (final MapEntry(key: phone, value: role) in roles.entries)
        _PhoneCard(phone: phone, role: role, canMove: !asks),
      const _SendCard(),
      if (idle.isNotEmpty || roles.isEmpty) _IdleCard(phones: idle),
    ];
    return YfPage(
      title: 'Screens',
      back: false,
      maxWidth: 1120,
      actions: [
        InlineButton(
          label: 'Find screens',
          icon: Ph.magnifyingGlass,
          onPage: true,
          onTap: () => ref.invalidate(pcScreensProvider),
        ),
      ],
      children: [
        for (final r in roles.values)
          if (r.problem != null)
            FailureCard(
              failure: r.problem!,
              onFix: () => tryIt(context, () => core.run(const RunSetup('screens'))),
            ),
        _MapCard(all: all, roles: roles),
        LayoutBuilder(
          builder: (context, box) {
            final n = (box.maxWidth / 300).floor().clamp(1, 3);
            const gap = YfSpace.blocks;
            final w = (box.maxWidth - gap * (n - 1)) / n;
            return Wrap(
              spacing: gap,
              runSpacing: gap,
              children: [for (final c in cards) SizedBox(width: w, child: c)],
            );
          },
        ),
      ],
    );
  }
}

class _MapCard extends ConsumerWidget {
  const _MapCard({required this.all, required this.roles});

  final AsyncValue<PcScreens> all;
  final Map<Device, RoleStatus> roles;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    final displays = all.value?.displays ?? const <Map<String, Object?>>[];
    final own = displays.where((d) => d.str('phone').isEmpty).toList();
    var n = 0;
    Rect at(Map<String, Object?> d) =>
        Rect.fromLTWH(d.num0('x'), d.num0('y'), d.num0('width', 1920), d.num0('height', 1080));
    Widget picture(Map<String, Object?>? d) => d == null
        ? const SampleDesktop(windows: false)
        : ScreenShot(source: displaySource(d.str('id')), asks: all.value?.asks ?? false);
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Drag to match your desk', style: YfType.strong.copyWith(color: p.ink)),
          if (own.isEmpty)
            SizedBox(
              height: 200,
              child: Center(
                child: all.isLoading
                    ? const CircularProgressIndicator()
                    : Text(
                        all.error is AppFailure
                            ? (all.error! as AppFailure).message
                            : 'This computer does not say where its screens are.',
                        textAlign: TextAlign.center,
                        style: YfType.body.copyWith(color: p.inkSoft),
                      ),
              ),
            )
          else
            DeskMap(
              height: 340,
              screens: [
                for (final d in own)
                  DeskScreen(
                    id: d.str('id'),
                    name: '${++n} ${d.str('name')}',
                    at: at(d),
                    picture: picture(d),
                  ),
                for (final MapEntry(key: phone, value: r) in roles.entries)
                  if (r.settings.str('mode', 'extend') == 'extend')
                    DeskScreen(
                      id: phone.id,
                      name: '${++n} ${phone.name}',
                      size: Size(r.settings.num0('w', 1280), r.settings.num0('h', 720)),
                      side: Side.of(r.settings['side']),
                      beside: r.settings.str('beside'),
                      picture: picture(
                        displays.where((d) => d.str('phone') == phone.id).firstOrNull,
                      ),
                    ),
              ],
              onMoved: (id, beside, side) => tryIt(
                context,
                () =>
                    core.run(ChangeRole(id, RoleId.screen, {'side': side.name, 'beside': beside})),
              ),
            ),
        ],
      ),
    );
  }
}

/// How a screen looks now, a few times a minute.
class ScreenShot extends ConsumerStatefulWidget {
  const ScreenShot({super.key, required this.source, required this.asks});

  final Map<String, Object?> source;

  /// The system would ask the person before each look.
  final bool asks;

  @override
  ConsumerState<ScreenShot> createState() => _ScreenShotState();
}

class _ScreenShotState extends ConsumerState<ScreenShot> {
  Timer? _again;
  Uint8List? _jpg;

  @override
  void initState() {
    super.initState();
    unawaited(_look());
  }

  @override
  void didUpdateWidget(ScreenShot old) {
    super.didUpdateWidget(old);
    if (!mapEquals(old.source, widget.source)) unawaited(_look());
  }

  Future<void> _look() async {
    _again?.cancel();
    final core = ref.read(coreProvider);
    if (widget.asks || core is FakeCore) return;
    var wait = const Duration(seconds: 5);
    try {
      final v = await core.ask('screens.shot', {'source': widget.source, 'w': 640});
      if (!mounted) return;
      setState(() => _jpg = base64Decode(v.str('jpg')));
    } on AppFailure {
      wait = const Duration(seconds: 20);
    }
    if (mounted) _again = Timer(wait, () => unawaited(_look()));
  }

  @override
  void dispose() {
    _again?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final j = _jpg;
    if (j != null) return Image.memory(j, fit: BoxFit.cover, gaplessPlayback: true);
    return SampleDesktop(windows: ref.watch(coreProvider) is FakeCore);
  }
}

class _PhoneCard extends ConsumerWidget {
  const _PhoneCard({required this.phone, required this.role, required this.canMove});

  final Device phone;
  final RoleStatus role;

  /// Whether programs may move windows of others here.
  final bool canMove;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final v = role.settings;
    final core = ref.read(coreProvider);
    final mode = v.str('mode', 'extend');
    final keep = v.str('keep');
    void set(Map<String, Object?> patch) =>
        unawaited(tryIt(context, () => core.run(ChangeRole(phone.id, RoleId.screen, patch))));
    final touch = v.yes('touch', or: true);
    final pen = v.yes('pressure', or: true);
    final how = [
      switch (mode) {
        'mirror' => 'Mirrored',
        'app' => 'One app',
        _ => 'Extended',
      },
      if (touch && pen) 'touch and pen on' else if (touch) 'touch on' else if (pen) 'pen on',
    ].join(', ');
    return YfCard.rows([
      YfRow(
        icon: Ph.deviceMobile,
        title: phone.name,
        detail: how,
        trailing: YfPill(phone.via ?? ''),
      ),
      LiveSlider(
        label: 'Sharpness',
        value: sharpnessToPercent(v.num0('sharpness', 16)),
        onChanged: (x) => set({'sharpness': percentToSharpness(x)}),
      ),
      LiveSlider(
        label: 'Smoothness',
        min: 10,
        max: 60,
        unit: 'fps',
        value: v.num0('fps', 60),
        onChanged: (x) => set({'fps': x.round()}),
      ),
      if (mode == 'extend' && canMove)
        YfSwitchRow(
          icon: Ph.appWindow,
          title: keep.isEmpty ? 'Keep an app here always' : 'Keep $keep here always',
          value: keep.isNotEmpty,
          onChanged: (on) async {
            if (!on) return set({'keep': ''});
            final app = await _pickApp(context);
            if (app != null) set({'keep': app});
          },
        ),
      YfSwitchRow(
        icon: Ph.moon,
        title: 'Sleep with the PC',
        value: v.yes('sleep', or: true),
        onChanged: (on) => set({'sleep': on}),
      ),
      YfQuietButton(
        label: 'Stop this screen',
        icon: Ph.stop,
        onTap: () => tryIt(context, () => core.run(StopRole(phone.id, RoleId.screen))),
      ),
    ]);
  }

  Future<String?> _pickApp(BuildContext context) => showYfSheet<String>(
    context,
    builder: (context) => Consumer(
      builder: (context, ref, _) {
        final p = context.yf;
        final apps = {
          for (final w
              in ref.watch(pcScreensProvider).value?.windows ?? const <Map<String, Object?>>[])
            w.str('app'),
        }.where((a) => a.isNotEmpty).toList()..sort();
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.s,
          children: [
            Text('Which app stays there?', style: YfType.heading.copyWith(color: p.ink)),
            if (apps.isEmpty)
              Text(
                'No app has a window open. Open it first, then come back.',
                style: YfType.body.copyWith(color: p.inkSoft),
              ),
            for (final a in apps)
              YfRow(icon: iconForApp(a), title: a, onTap: () => Navigator.of(context).pop(a)),
          ],
        );
      },
    ),
  );
}

class _IdleCard extends ConsumerWidget {
  const _IdleCard({required this.phones});

  final List<Device> phones;

  @override
  Widget build(BuildContext context, WidgetRef ref) => YfCard.rows([
    if (phones.isEmpty)
      const YfRow(
        icon: Ph.deviceMobile,
        title: 'No phone here',
        detail: 'Connect a phone or tablet, and it can be one more screen.',
        trailing: SizedBox.shrink(),
      ),
    for (final d in phones)
      YfRow(
        icon: Ph.deviceMobile,
        title: d.name,
        detail: 'Not a screen yet',
        trailing: InlineButton(
          label: 'Use it',
          onTap: () => openOnPhone(context, ref.read(coreProvider), d, 'extended'),
        ),
      ),
  ]);
}

class _SendCard extends ConsumerWidget {
  const _SendCard();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final lesson = ref.watch(topicProvider('class'));
    final sharing = lesson?.yes('on') ?? false;
    return YfCard.rows([
      YfRow(
        icon: Ph.gridFour,
        title: 'Video wall',
        detail: 'One picture over many devices',
        onTap: () => showYfSheet<void>(context, builder: (_) => const _WallSheet()),
      ),
      YfRow(
        icon: Ph.users,
        title: 'Share to a class',
        detail: sharing ? classWatching(lesson!) : 'Up to 30 browsers, view only',
        onTap: () => showYfSheet<void>(context, builder: (_) => const _ClassSheet()),
      ),
      YfRow(
        icon: Ph.screencast,
        title: 'Send to a TV',
        detail: 'Any screen or window of this computer',
        onTap: () => showYfSheet<void>(context, builder: (_) => const _TvSheet()),
      ),
    ]);
  }
}

class _WallSheet extends ConsumerWidget {
  const _WallSheet();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    final wall = ref.watch(topicProvider('wall')) ?? const <String, Object?>{};
    final tiles = wall.maps('tiles');
    final part = {for (final t in tiles) t.str('id')};
    final on = wall.yes('showing');
    final phones = ref.live.devices.where(
      (d) => d.kind.isPhone && d.link == LinkStatus.connected && !part.contains(d.id),
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Video wall', style: YfType.heading.copyWith(color: p.ink)),
        if (tiles.isEmpty)
          Text(
            'Add phones and tablets, and they become one big picture. One photo with any of them '
            'lines them up.',
            style: YfType.body.copyWith(color: p.inkSoft),
          )
        else
          WallMap(ratio: wall.num0('ratio', 1), tiles: tiles),
        for (final d in phones)
          YfRow(
            icon: Ph.deviceMobile,
            title: d.name,
            trailing: InlineButton(
              label: 'Add',
              icon: Ph.plus,
              onTap: () => openOnPhone(context, core, d, 'wall'),
            ),
          ),
        YfRow(
          icon: Ph.monitor,
          title: 'What it shows',
          detail: ref.sourceName(_source(wall)),
          onTap: () async {
            final s = await pickSource(context, title: 'Show on the wall');
            if (s != null) core.hint('wall.source', {'source': s});
          },
        ),
        YfPrimaryButton(
          label: on ? 'Stop the wall' : 'Show the picture',
          icon: on ? Ph.stop : Ph.play,
          onTap: tiles.isEmpty ? null : () => core.hint('wall.show', {'on': !on}),
        ),
      ],
    );
  }
}

Map<String, Object?> _source(Map<String, Object?> v) => switch (v['source']) {
  final Map<Object?, Object?> m => {for (final e in m.entries) '${e.key}': e.value},
  _ => const {},
};

class _ClassSheet extends ConsumerWidget {
  const _ClassSheet();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    final lesson = ref.watch(topicProvider('class')) ?? const <String, Object?>{};
    final on = lesson.yes('on');
    Future<void> start(Map<String, Object?> source) =>
        tryIt(context, () => core.ask('class.start', {'source': source}));
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Share to a class', style: YfType.heading.copyWith(color: p.ink)),
        if (on) ...[
          ClassCode(lesson: lesson),
          YfRow(
            icon: Ph.monitor,
            title: ref.sourceName(_source(lesson)),
            detail: classWatching(lesson),
            onTap: () async {
              final s = await pickSource(context, title: 'Show to the class');
              if (s != null && context.mounted) await start(s);
            },
          ),
          YfQuietButton(
            label: 'Stop sharing',
            icon: Ph.stop,
            danger: true,
            onTap: () => tryIt(context, () => core.ask('class.stop')),
          ),
        ] else ...[
          Text(
            'Everybody in the same Wi-Fi can look at one screen in their browser. No app needed.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
          YfPrimaryButton(
            label: 'Start sharing',
            icon: Ph.users,
            onTap: () async {
              final s = await pickSource(context, title: 'Show to the class');
              if (s != null && context.mounted) await start(s);
            },
          ),
        ],
      ],
    );
  }
}

class _TvSheet extends ConsumerStatefulWidget {
  const _TvSheet();

  @override
  ConsumerState<_TvSheet> createState() => _TvSheetState();
}

class _TvSheetState extends ConsumerState<_TvSheet> {
  bool _busy = false;

  Future<void> _send() async {
    final s = await pickSource(context, title: 'Show on the TV');
    if (s == null || !mounted) return;
    setState(() => _busy = true);
    await tryIt(
      context,
      () => ref
          .read(coreProvider)
          .ask('tv.show', {'screen': 'pc', 'source': s}, '', const Duration(seconds: 40)),
    );
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final tv = ref.watch(topicProvider('tv')) ?? const <String, Object?>{};
    final shown = tv.inner('showing');
    final on = tv.str('state') == 'on';
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Send to a TV', style: YfType.heading.copyWith(color: p.ink)),
        const TvList(),
        if (tv.str('state') != 'none') TvDoor(tv: tv),
        if (shown != null) ...[
          Text(
            'On the TV: ${shown.str('title')}. It is one or two seconds late.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
          YfQuietButton(
            label: 'Take it off the TV',
            icon: Ph.stop,
            danger: true,
            onTap: () => tryIt(context, () => ref.read(coreProvider).ask('tv.stop')),
          ),
        ] else if (on && tv.yes('can_show'))
          YfPrimaryButton(
            label: 'Choose what to show',
            icon: Ph.screencast,
            busy: _busy,
            onTap: _busy ? null : _send,
          )
        else if (on)
          Text(
            'This TV has a remote, but it does not show things from other devices.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
      ],
    );
  }
}

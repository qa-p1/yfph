import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/screen_parts.dart';
import 'package:yfph/phone/screens/screen_view.dart';
import 'package:yfph/phone/wall/shelf.dart';
import 'package:yfph/ui/wall_parts.dart';
import 'package:yfph/phone/wall/wall_scan.dart';
import 'package:yfph/ui/class_code.dart';
import 'package:yfph/ui/parts.dart';

/// Old devices as one big picture, a photo frame, a clock or a lamp (`Wall.png`).
class WallScreen extends ConsumerStatefulWidget {
  const WallScreen({super.key, this.now});

  /// Tests give their own time to the clock.
  final DateTime Function()? now;

  @override
  ConsumerState<WallScreen> createState() => _WallScreenState();
}

class _WallScreenState extends ConsumerState<WallScreen> {
  late final CoreApi _core;
  final _subs = <StreamSubscription<Object?>>[];

  /// The mark this device shows for the photo.
  List<bool>? _cells;
  int _across = 0;

  /// A frame, clock or lamp over the whole glass.
  bool _full = false;

  /// The person closed the big picture on this device while the others go on.
  bool _away = false;
  bool _photographing = false;
  bool _streaming = false;
  Size? _joined;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    _subs.addAll([
      _core.told('wall.mark').listen((e) {
        final cells = e.v['cells'];
        setState(() {
          _cells = cells is List ? [for (final c in cells) c == true] : null;
          _across = e.v.num0('across').round();
        });
      }),
      _core.told('wall').listen((e) {
        if (e.v.containsKey('q')) return;
        if (e.v['showing'] != true && _away) setState(() => _away = false);
      }),
    ]);
  }

  @override
  void dispose() {
    for (final s in _subs) {
      unawaited(s.cancel());
    }
    _leave();
    super.dispose();
  }

  void _leave() {
    if (_joined != null) _core.hint('wall.leave', const {});
    _joined = null;
    if (_streaming) {
      _streaming = false;
      unawaited(_core.run(StopRole(_core.now.me.id, RoleId.wall)).catchError((Object _) {}));
    }
  }

  void _join(Size page, EdgeInsets cut) {
    if (page == _joined || page.isEmpty) return;
    _joined = page;
    final mark = markOn(page, cut);
    _core.hint('wall.join', {
      'name': _core.now.me.name,
      'w': page.width,
      'h': page.height,
      'mark': {'x': mark.left, 'y': mark.top, 'w': mark.width, 'h': mark.height},
    });
  }

  /// Does after this frame what the page needs now: being part of the wall, and the picture.
  void _settle(BuildContext context, {required bool part, required bool stream}) {
    final (page, cut) = (MediaQuery.sizeOf(context), MediaQuery.paddingOf(context));
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (part) {
        _join(page, cut);
      } else if (_joined != null || _streaming) {
        _leave();
      }
      if (part && stream != _streaming) {
        _streaming = stream;
        if (stream) {
          unawaited(ref.startRole(this.context, RoleId.wall, {'show': true}));
          // Then the computer says again which part is ours.
          _joined = null;
          _join(page, cut);
        } else {
          ref.stopRole(RoleId.wall);
        }
      }
    });
  }

  Future<void> _scan() async {
    setState(() => _photographing = true);
    final done = await Navigator.of(context)
        .push(MaterialPageRoute<bool>(builder: (_) => const WallScan(), fullscreenDialog: true));
    if (!mounted) return;
    setState(() {
      _photographing = false;
      _joined = null;
    });
    if (done ?? false) say(context, 'Lined up. The picture is on all of them.');
  }

  @override
  Widget build(BuildContext context) {
    final tab = ref.kept('wall.tab', 'wall');
    final wall = ref.watch(topicProvider('wall'));
    final reach = ref.watch(reachableProvider) != null;
    final tiles = wall?.maps('tiles') ?? const <Map<String, Object?>>[];
    final me = ref.live.me.id;
    final mine = tiles.any((t) => t.str('id') == me);
    final showing = (wall?.yes('showing') ?? false) && mine && !_away;
    final part = reach && tab == 'wall' && !_photographing;
    _settle(context, part: part, stream: part && showing && _cells == null);

    if (part && _cells != null) {
      return EdgePage(
        brightness: 1,
        onClose: () => setState(() => _cells = null),
        child: MarkView(cells: _cells!, across: _across),
      );
    }
    if (part && showing) {
      final cut = ref.myRole(RoleId.wall).settings['part'];
      return EdgePage(
        onClose: () => setState(() => _away = true),
        actions: [
          YfQuietButton(
            label: 'Stop on all',
            icon: Ph.stop,
            expand: false,
            onTap: () => _core.hint('wall.show', const {'on': false}),
          ),
        ],
        child: WallPart(
          cut: cut is Map ? {for (final e in cut.entries) '${e.key}': e.value} : const {},
          child: const ScreenView(
            role: RoleId.wall,
            touch: false,
            fit: BoxFit.fill,
            sample: BeachPicture(),
          ),
        ),
      );
    }
    if (_full && tab != 'wall') return _shelf(tab);

    return YfPage(
      title: 'Wall and frame',
      bottom: tab == 'wall'
          ? _wallButton(wall, tiles)
          : YfPrimaryButton(
              label: switch (tab) {
                'frame' => 'Show the photos',
                'clock' => 'Show the clock',
                _ => 'Light up',
              },
              onTap: () => setState(() => _full = true),
            ),
      children: [
        YfSegmented<String>(
          values: const ['wall', 'frame', 'clock', 'light'],
          labels: const ['Video wall', 'Frame', 'Clock', 'Light'],
          value: tab,
          onChanged: (t) => ref.keep('wall.tab', t),
        ),
        ...switch (tab) {
          'frame' => [
            _Picture(child: PhotoFrame(key: ValueKey(ref.kept('frame.pc', true)))),
            const _FrameSettings(),
          ],
          'clock' => [_Picture(child: ShelfClock(now: widget.now)), const _ClockSettings()],
          'light' => [
            _Picture(
              child: _Lamp(
                warmth: ref.kept('lamp.warmth', 70.0),
                brightness: ref.kept('lamp.brightness', 85.0),
                icon: true,
              ),
            ),
            const _LampSettings(),
          ],
          _ => [
            if (!reach)
              const YfCard(
                child: YfRow(
                  icon: Ph.plugs,
                  title: 'No computer connected',
                  detail: 'The computer spreads one picture over all your devices.',
                  trailing: SizedBox.shrink(),
                ),
              )
            else ...[
              if (tiles.isNotEmpty)
                WallMap(ratio: wall!.num0('ratio', 1), tiles: tiles, me: me)
              else
                const SizedBox(height: 200, child: Center(child: CircularProgressIndicator())),
              _WallSettings(wall: wall ?? const {}, alone: tiles.length < 2, onScan: _scan),
            ],
          ],
        },
      ],
    );
  }

  Widget? _wallButton(Map<String, Object?>? wall, List<Map<String, Object?>> tiles) {
    if (tiles.isEmpty) return null;
    final on = wall!.yes('showing');
    return YfPrimaryButton(
      label: on ? 'Stop the wall' : 'Show the picture',
      icon: on ? Ph.stop : Ph.play,
      trailing: tiles.length == 1 ? '1 device' : '${tiles.length} devices',
      onTap: () {
        setState(() => _away = false);
        _core.hint('wall.show', {'on': !on});
      },
    );
  }

  Widget _shelf(String tab) {
    void close() => setState(() => _full = false);
    if (tab == 'light') {
      final (w, b) = (ref.kept('lamp.warmth', 70.0), ref.kept('lamp.brightness', 85.0));
      return EdgePage(
        brightness: (b / 100).clamp(0.02, 1),
        onClose: close,
        child: _Lamp(warmth: w, brightness: 100),
      );
    }
    final sleeps = ref.kept('frame.sleep', true);
    return RoomLight(
      builder: (context, dark) {
        final sleep = dark && sleeps && tab == 'frame';
        return EdgePage(
          // A clock stays readable at night, but does not light up the room.
          brightness: sleep || (dark && tab == 'clock') ? 0.02 : null,
          onClose: close,
          child: sleep
              ? const SizedBox.expand()
              : tab == 'clock'
              ? ShelfClock(now: widget.now)
              : PhotoFrame(
                  every: Duration(seconds: ref.kept('frame.every', 30)),
                  dark: sleep,
                ),
        );
      },
    );
  }
}

/// What fills the glass later, small.
class _Picture extends StatelessWidget {
  const _Picture({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => ClipRRect(
    borderRadius: BorderRadius.circular(YfRadii.picture),
    child: SizedBox(height: 300, child: child),
  );
}

class _WallSettings extends ConsumerWidget {
  const _WallSettings({required this.wall, required this.alone, required this.onScan});

  final Map<String, Object?> wall;
  final bool alone;
  final VoidCallback onScan;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    final lesson = ref.watch(topicProvider('class'));
    final sharing = lesson?.yes('on') ?? false;
    final source = wall['source'];
    final now = source is Map
        ? {for (final e in source.entries) '${e.key}': e.value}
        : const <String, Object?>{};
    return YfCard.rows([
      if (alone)
        Text(
          'Open this page on your other phones and tablets. They all become one picture.',
          style: YfType.body.copyWith(color: p.inkSoft),
        ),
      YfRow(
        icon: Ph.cornersOut,
        title: 'Line them up',
        detail: wall.yes('lined_up')
            ? 'Done. Moved one? Take a new photo.'
            : 'Take one photo of all the screens',
        trailing: YfPill('Scan', accent: !alone),
        onTap: onScan,
      ),
      YfRow(
        icon: Ph.monitor,
        title: 'What it shows',
        detail: ref.sourceName(now),
        onTap: () async {
          final s = await pickSource(context, title: 'Show on the wall');
          if (s != null) core.hint('wall.source', {'source': s});
        },
      ),
      YfSwitchRow(
        icon: Ph.users,
        title: 'One to many',
        detail: sharing ? classWatching(lesson!) : 'Show this screen on every device in class',
        value: sharing,
        onChanged: (on) => tryIt(
          context,
          () => on ? core.ask('class.start', {'source': now}) : core.ask('class.stop'),
        ),
      ),
      if (sharing) ClassCode(lesson: lesson!),
    ]);
  }
}

class _FrameSettings extends ConsumerWidget {
  const _FrameSettings();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final fromPc = ref.kept('frame.pc', true);
    final measures = ref.live.me.kind == DeviceKind.android;
    return YfCard.rows([
      YfSwitchRow(
        icon: Ph.shuffle,
        title: 'Shuffle photos from ${ref.pcName}',
        value: fromPc,
        onChanged: (v) => ref.keep('frame.pc', v),
      ),
      if (!fromPc) const _OwnPhotosRow(),
      if (measures)
        YfSwitchRow(
          icon: Ph.moon,
          title: 'Sleep when the room is dark',
          value: ref.kept('frame.sleep', true),
          onChanged: (v) => ref.keep('frame.sleep', v),
        ),
      YfChips<int>(
        inCard: true,
        choices: const [
          YfChoice(10, '10 seconds'),
          YfChoice(30, '30 seconds'),
          YfChoice(300, '5 minutes'),
          YfChoice(3600, '1 hour'),
        ],
        value: ref.kept('frame.every', 30),
        onChanged: (v) => ref.keep('frame.every', v),
      ),
    ]);
  }
}

class _OwnPhotosRow extends StatefulWidget {
  const _OwnPhotosRow();

  @override
  State<_OwnPhotosRow> createState() => _OwnPhotosRowState();
}

class _OwnPhotosRowState extends State<_OwnPhotosRow> {
  int _n = 0;

  @override
  void initState() {
    super.initState();
    unawaited(_count());
  }

  Future<void> _count() async {
    final n = (await OwnPhotos.all()).length;
    if (mounted) setState(() => _n = n);
  }

  Future<void> _add() async {
    final f = await pickFile(photo: true);
    if (f == null) return;
    await OwnPhotos.add(f.name, f.bytes);
    await _count();
  }

  @override
  Widget build(BuildContext context) => YfRow(
    icon: Ph.image,
    title: 'Photos on this phone',
    detail: switch (_n) {
      0 => 'Add the first one',
      1 => '1 photo',
      _ => '$_n photos',
    },
    trailing: _n == 0
        ? null
        : YfIconButton(
            icon: Ph.trash,
            label: 'Take them all out',
            onTap: () async {
              await OwnPhotos.clear();
              await _count();
            },
          ),
    onTap: _add,
  );
}

class _ClockSettings extends ConsumerWidget {
  const _ClockSettings();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final event = ref.kept('clock.event', true);
    final agenda = event ? ref.watch(topicProvider('agenda')) : null;
    final set = agenda?.yes('set') ?? true;
    Future<void> choose() async {
      final link = await askText(
        context,
        title: 'Address of your calendar',
        yes: 'Use this calendar',
        hint: 'It ends in .ics',
        max: 600,
        keyboard: TextInputType.url,
      );
      if (link == null || !context.mounted) return;
      await tryIt(context, () => ref.read(coreProvider).ask('agenda.set', {'link': link}));
    }

    return YfCard.rows([
      YfSwitchRow(
        icon: Ph.calendarDots,
        title: 'Next event from the PC',
        value: event,
        onChanged: (v) => ref.keep('clock.event', v),
      ),
      if (event && ref.watch(reachableProvider) != null)
        YfRow(
          icon: Ph.link,
          title: set ? 'Change the calendar' : 'Choose your calendar',
          detail: 'Google, Outlook and Apple give you its address in their settings.',
          onTap: choose,
        ),
      YfSwitchRow(
        icon: Ph.gauge,
        title: 'PC temperature',
        value: ref.kept('clock.temp', true),
        onChanged: (v) => ref.keep('clock.temp', v),
      ),
    ]);
  }
}

class _LampSettings extends ConsumerWidget {
  const _LampSettings();

  @override
  Widget build(BuildContext context, WidgetRef ref) => YfCard.rows([
    LiveSlider(
      label: 'Warmth',
      value: ref.kept('lamp.warmth', 70.0),
      onChanged: (v) => ref.keep('lamp.warmth', v),
    ),
    LiveSlider(
      label: 'Brightness',
      value: ref.kept('lamp.brightness', 85.0),
      onChanged: (v) => ref.keep('lamp.brightness', v),
    ),
  ], gap: 0);
}

class _Lamp extends StatelessWidget {
  const _Lamp({required this.warmth, required this.brightness, this.icon = false});

  final double warmth;
  final double brightness;
  final bool icon;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: Color.lerp(
      YfSwatch.night.color,
      lampColor(warmth),
      0.15 + brightness.clamp(0, 100) / 100 * 0.85,
    )!,
    child: SizedBox.expand(
      child: icon ? Center(child: Icon(Ph.lamp, size: 90, color: YfSwatch.night.color)) : null,
    ),
  );
}

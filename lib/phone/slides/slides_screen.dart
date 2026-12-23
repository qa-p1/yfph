import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/phone/slides/talk_timer.dart';
import 'package:yfph/ui/parts.dart';

/// Presenting: next and back, the notes, a clock, and pointing at the slide (`Slides.png`, always
/// dark).
class SlidesScreen extends ConsumerStatefulWidget {
  const SlidesScreen({super.key, this.timer, this.system});

  final TalkTimer? timer;
  final PhoneSystem? system;

  @override
  ConsumerState<SlidesScreen> createState() => _SlidesScreenState();
}

class _SlidesScreenState extends ConsumerState<SlidesScreen> {
  late final CoreApi _core = ref.read(coreProvider);
  late final TalkTimer _timer = widget.timer ?? TalkTimer.instance;
  late final PhoneSystem _system = widget.system ?? PhoneSystem.instance;
  late final StreamSubscription<Object?> _volume;
  late final _air = AirPointing(_onAir);
  String _kind = 'laser';
  Offset _at = const Offset(0.5, 0.5);
  DateTime _sent = DateTime(0);
  String? _key;
  Timer? _hold;
  bool _pointing = false;
  bool _newLine = true;

  /// The keys of the program in front, or those that nearly all share.
  Map<String, List<int>> _keys = const {};
  static const _usual = {
    'next': [Hid.right],
    'back': [Hid.left],
    'black': [0x05],
    'white': [0x1A],
    'start': [0x3E],
    'end': [Hid.escape],
  };

  @override
  void initState() {
    super.initState();
    if (!_timer.running) {
      _timer
        ..reset()
        ..start();
    }
    unawaited(_system.call<void>('volume_keys', true));
    _volume = _system.on('volume').listen((v) => _onVolume('$v'));
  }

  @override
  void dispose() {
    _hold?.cancel();
    _air.stop();
    if (_pointing) _core.hint('slides.hide');
    unawaited(_volume.cancel());
    unawaited(_system.call<void>('volume_keys', false));
    super.dispose();
  }

  void _press(String action) => _core.input(ComboInput(_keys[action] ?? _usual[action]!));

  /// A short press goes on or back, a long one points for as long as it lasts. An iPhone does not
  /// tell when the key is let go, so there it only goes through the slides.
  void _onVolume(String what) {
    if (defaultTargetPlatform == TargetPlatform.iOS) {
      return _press(what == 'up' ? 'back' : 'next');
    }
    if (what == 'let') {
      _hold?.cancel();
      if (_pointing) {
        _endPoint();
      } else if (_key case final key?) {
        _press(key == 'up' ? 'back' : 'next');
      }
      _key = null;
      return;
    }
    _key = what;
    _hold?.cancel();
    _hold = Timer(const Duration(milliseconds: 350), () {
      _startPoint(const Offset(0.5, 0.5));
      _air.start();
    });
  }

  void _startPoint(Offset at) {
    setState(() => _pointing = true);
    _newLine = true;
    _at = at;
    _sent = DateTime(0);
    _point();
  }

  void _onAir(Offset by) => _moveTo(_at + Offset(by.dx / 0.52, by.dy / 0.32));

  void _moveTo(Offset to) {
    if (!_pointing) return;
    _at = Offset(to.dx.clamp(0.0, 1.0), to.dy.clamp(0.0, 1.0));
    _point();
  }

  void _point() {
    final now = DateTime.now();
    if (now.difference(_sent) < const Duration(milliseconds: 16)) return;
    _sent = now;
    if (_kind == 'draw') {
      _core.hint('slides.ink', {'x': _at.dx, 'y': _at.dy, 'new': _newLine});
      _newLine = false;
    } else {
      _core.hint('slides.point', {'kind': _kind, 'x': _at.dx, 'y': _at.dy});
    }
  }

  void _endPoint() {
    if (!_pointing) return;
    _air.stop();
    setState(() => _pointing = false);
    _core.hint('slides.hide');
  }

  Future<void> _clock() => showYfSheet<void>(
    context,
    builder: (context) => ListenableBuilder(
      listenable: _timer,
      builder: (context, _) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        spacing: YfSpace.m,
        children: [
          Text(
            TalkTimer.clock(_timer.elapsed),
            style: YfType.display.copyWith(color: context.yf.ink),
          ),
          Text('How long is your talk?', style: YfType.strong.copyWith(color: context.yf.ink)),
          YfChips<int>(
            choices: [
              for (final m in const [10, 15, 20, 30, 45, 60, 90]) YfChoice(m, '$m min'),
            ],
            value: _timer.length.inMinutes,
            onChanged: (m) => _timer.set(length: Duration(minutes: m)),
          ),
          YfQuietButton(
            label: _timer.running ? 'Pause the clock' : 'Go on',
            icon: _timer.running ? Ph.pause : Ph.play,
            onTap: () => _timer.running ? _timer.pause() : _timer.start(),
          ),
          YfQuietButton(
            label: 'Start from zero',
            icon: Ph.arrowCounterClockwise,
            onTap: _timer.reset,
          ),
        ],
      ),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final news = ref.watch(topicProvider('slides'));
    final slide = _map(news?['slide']);
    final reachable = ref.watch(reachableProvider) != null;
    final bluetooth = ref.watch(bluetoothProvider).inUse;
    final kind = ref.live.devices.where((d) => d.kind.isComputer && d.active).firstOrNull?.kind;
    final front = ref.watch(shortcutBookProvider).value?.inFront(ref.live.computer);
    final keys = bluetooth != null ? null : front?.on(kind);
    _keys = keys != null && keys.containsKey('next') ? keys : _usual;
    final points = reachable && news != null && news.yes('points', or: true);
    final screens = news?.maps('screens') ?? const <Map<String, Object?>>[];
    final jpg = news?.str('jpg') ?? '';

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: 'Presenting',
            actions: [
              ListenableBuilder(
                listenable: _timer,
                builder: (context, _) => YfPress(
                  radius: YfRadii.chip,
                  label: 'Clock, ${TalkTimer.clock(_timer.elapsed)}',
                  onTap: () => unawaited(_clock()),
                  child: ExcludeSemantics(child: YfLive(TalkTimer.clock(_timer.elapsed))),
                ),
              ),
            ],
            children: [
              if (!reachable && bluetooth == null)
                const YfCard(
                  child: YfRow(
                    icon: Ph.plugs,
                    title: 'Not connected to a computer',
                    detail: 'The buttons work again once it is back.',
                  ),
                ),
              if (points)
                _Slide(
                  jpg: jpg,
                  ratio: news.num0('ratio', 16 / 9),
                  title: slide?.str('title') ?? '',
                  onDown: _startPoint,
                  onMove: _moveTo,
                  onUp: _endPoint,
                ),
              if (slide != null)
                Row(
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  spacing: YfSpace.m,
                  children: [
                    Text(
                      'Slide ${slide.num0('number').toInt()} of ${slide.num0('count').toInt()}',
                      style: YfType.strong.copyWith(color: p.ink),
                    ),
                    if (slide.str('next').isNotEmpty)
                      Flexible(
                        child: Text(
                          'Next: “${slide.str('next')}”',
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: YfType.caption.copyWith(color: p.inkSoft),
                        ),
                      ),
                  ],
                ),
              if (slide != null && slide.str('notes').isNotEmpty)
                YfCard(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: YfSpace.s,
                    children: [
                      Text('Your notes', style: YfType.caption.copyWith(color: p.inkSoft)),
                      Text(slide.str('notes'), style: YfType.strong.copyWith(color: p.ink)),
                    ],
                  ),
                ),
              Row(
                spacing: YfSpace.m,
                children: [
                  YfIconButton(
                    icon: Ph.caretLeft,
                    label: 'Back',
                    size: 84,
                    color: p.surface,
                    iconColor: p.ink,
                    onTap: () => _press('back'),
                  ),
                  Expanded(
                    child: YfPress(
                      onTap: () => _press('next'),
                      radius: YfRadii.picture,
                      color: p.accent,
                      haptic: true,
                      label: 'Next slide',
                      child: ExcludeSemantics(
                        child: SizedBox(
                          height: 130,
                          child: Row(
                            mainAxisAlignment: MainAxisAlignment.center,
                            spacing: YfSpace.s,
                            children: [
                              Text('Next', style: YfType.headline.copyWith(color: p.onAccent)),
                              Icon(Ph.caretRight, size: 24, color: p.onAccent),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
              if (points) ...[
                YfSegmented<String>(
                  values: const ['laser', 'spotlight', 'magnify', 'draw'],
                  labels: const ['Laser', 'Spotlight', 'Magnify', 'Draw'],
                  value: _kind,
                  onChanged: (m) => setState(() => _kind = m),
                ),
                if (_kind == 'draw')
                  YfQuietButton(
                    label: 'Wipe the lines',
                    icon: Ph.eraser,
                    onPage: true,
                    onTap: () => _core.hint('slides.clear'),
                  )
                else
                  Text(
                    defaultTargetPlatform == TargetPlatform.iOS
                        ? 'Slide a finger over the picture to point.'
                        : 'Hold the volume key to point, or slide over the picture.',
                    textAlign: TextAlign.center,
                    style: YfType.caption.copyWith(color: p.inkSoft),
                  ),
              ] else if (reachable && news != null)
                Text(
                  'This computer lets no program draw over the slides, so there is no pointer.',
                  textAlign: TextAlign.center,
                  style: YfType.caption.copyWith(color: p.inkSoft),
                ),
              Row(
                spacing: YfSpace.cards,
                children: [
                  for (final (label, icon, action) in const [
                    ('Black screen', Ph.moon, 'black'),
                    ('White screen', Ph.sun, 'white'),
                  ])
                    Expanded(
                      child: YfQuietButton(
                        label: label,
                        icon: icon,
                        onPage: true,
                        onTap: () => _press(action),
                      ),
                    ),
                ],
              ),
              Row(
                spacing: YfSpace.cards,
                children: [
                  for (final (label, icon, action) in const [
                    ('Start show', Ph.presentationChart, 'start'),
                    ('End show', Ph.stop, 'end'),
                  ])
                    Expanded(
                      child: YfQuietButton(
                        label: label,
                        icon: icon,
                        onPage: true,
                        onTap: () => _press(action),
                      ),
                    ),
                ],
              ),
              ListenableBuilder(
                listenable: _timer,
                builder: (context, _) => YfCard(
                  child: YfSwitchRow(
                    icon: Ph.vibrate,
                    title: 'Buzz at 5 minutes left',
                    detail: 'Of ${_timer.length.inMinutes} minutes. Tap the clock to change it.',
                    value: _timer.buzz,
                    onChanged: (v) => _timer.set(buzz: v),
                  ),
                ),
              ),
              if (screens.length > 1) ...[
                const YfSection('Slides are on'),
                YfChips<String>(
                  choices: [
                    for (final s in screens) YfChoice(s.str('id'), s.str('name'), icon: Ph.monitor),
                  ],
                  value: news!.str('screen'),
                  onChanged: (id) => _core.hint('slides.screen', {'id': id}),
                ),
              ],
            ],
          );
        },
      ),
    );
  }

  static Map<String, Object?>? _map(Object? v) =>
      v is Map ? {for (final e in v.entries) '${e.key}': e.value} : null;
}

/// What the audience sees. A finger on it points there.
class _Slide extends StatelessWidget {
  const _Slide({
    required this.jpg,
    required this.ratio,
    required this.title,
    required this.onDown,
    required this.onMove,
    required this.onUp,
  });

  final String jpg;
  final double ratio;
  final String title;
  final ValueChanged<Offset> onDown;
  final ValueChanged<Offset> onMove;
  final VoidCallback onUp;

  @override
  Widget build(BuildContext context) => ClipRRect(
    borderRadius: BorderRadius.circular(YfRadii.picture),
    child: AspectRatio(
      aspectRatio: ratio.clamp(1.0, 2.4),
      child: LayoutBuilder(
        builder: (context, box) {
          Offset part(Offset o) => Offset(o.dx / box.maxWidth, o.dy / box.maxHeight);
          return Semantics(
            label: 'The slide. Slide a finger over it to point.',
            child: GestureDetector(
              behavior: HitTestBehavior.opaque,
              onPanDown: (d) => onDown(part(d.localPosition)),
              onPanUpdate: (d) => onMove(part(d.localPosition)),
              onPanEnd: (_) => onUp(),
              onPanCancel: onUp,
              child: jpg.isNotEmpty
                  ? Image.memory(
                      base64Decode(jpg),
                      fit: BoxFit.fill,
                      gaplessPlayback: true,
                      excludeFromSemantics: true,
                    )
                  : ColoredBox(
                      color: YfSwatch.sun.color,
                      child: Padding(
                        padding: const EdgeInsets.all(YfSpace.xl),
                        child: Align(
                          alignment: Alignment.centerLeft,
                          child: Text(
                            title.isEmpty ? 'Slide here to point' : title,
                            maxLines: 3,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.headline.copyWith(color: YfSwatch.sun.on),
                          ),
                        ),
                      ),
                    ),
            ),
          );
        },
      ),
    ),
  );
}

import 'dart:async';
import 'dart:convert';

import 'package:battery_plus/battery_plus.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' show HapticFeedback;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/snapper.dart';
import 'package:yfph/phone/shoot/film_roll.dart';
import 'package:yfph/phone/shoot/film_sheet.dart';
import 'package:yfph/ui/dim.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/screen_parts.dart';

enum _Tab { lapse, stop, remote }

/// How full the battery is, and whether it charges.
final shootBatteryProvider = Provider<Future<(int, bool)> Function()>((ref) {
  final b = Battery();
  return () async {
    try {
      final s = await b.batteryState;
      return (await b.batteryLevel, s == BatteryState.charging || s == BatteryState.full);
    } catch (_) {
      return (100, false);
    }
  };
});

/// Time-lapse, stop motion and a shutter from afar (`Shoot.png`, always dark).
class ShootScreen extends ConsumerStatefulWidget {
  const ShootScreen({super.key});

  @override
  ConsumerState<ShootScreen> createState() => _ShootScreenState();
}

class _ShootScreenState extends ConsumerState<ShootScreen> {
  late final CoreApi _core;
  late final Snapper _camera;
  final _system = PhoneSystem.instance;
  final _subs = <StreamSubscription<Object?>>[];
  _Tab _tab = _Tab.stop;
  bool _open = false;
  bool _front = false;
  bool _busy = false;
  String? _problem;

  /// What was made, with the button that opens it.
  ({String text, String path})? _made;

  /// A time-lapse that runs: when it began.
  DateTime? _running;
  Timer? _next;

  /// The seconds that are left before the photo.
  int? _count;
  Timer? _counting;
  Timer? _hand;
  Uint8List? _photo;

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    _camera = ref.read(snapperProvider);
    _tab = _Tab.values.asNameMap()[ref.keptNow('shoot.tab', 'stop')] ?? _Tab.stop;
    unawaited(_system.call<void>('volume_keys', true));
    _subs.addAll([
      _system.on('volume').listen((v) {
        if ('$v' == 'up' || '$v' == 'down') _shutter();
      }),
      _core.told('shoot.now').listen((_) {
        if (_tab == _Tab.remote) _countDown();
      }),
    ]);
    unawaited(_start());
    _enter();
  }

  @override
  void dispose() {
    for (final s in _subs) {
      unawaited(s.cancel());
    }
    unawaited(_system.call<void>('volume_keys', false));
    _next?.cancel();
    _counting?.cancel();
    _hand?.cancel();
    if (_tab == _Tab.remote) _core.hint('shoot.ready', const {'on': false});
    super.dispose();
  }

  Future<void> _start() async {
    setState(() {
      _open = false;
      _problem = null;
    });
    try {
      await _camera.open(front: _front);
      if (mounted) setState(() => _open = true);
    } on AppFailure catch (f) {
      if (mounted) setState(() => _problem = f.message);
    }
  }

  void _enter() {
    if (_tab != _Tab.remote) return;
    _core.hint('shoot.ready', {'on': true, 'name': _core.now.me.name});
    _lookForHand();
  }

  void _go(_Tab t) {
    if (t == _tab || _running != null) return;
    if (_tab == _Tab.remote) _core.hint('shoot.ready', const {'on': false});
    _counting?.cancel();
    _hand?.cancel();
    setState(() {
      _tab = t;
      _count = null;
      _made = null;
      _problem = _open ? null : _problem;
    });
    ref.keep('shoot.tab', t.name);
    _enter();
  }

  void _shutter() => switch (_tab) {
    _Tab.stop => unawaited(_take(ref.read(stopMotionProvider))),
    _Tab.lapse => _running == null ? unawaited(_begin()) : unawaited(_finish()),
    _Tab.remote => _countDown(),
  };

  Future<bool> _take(FilmRoll roll) async {
    if (_busy || !_open) return false;
    setState(() {
      _busy = true;
      _problem = null;
      _made = null;
    });
    try {
      await roll.add(await _camera.shoot());
      if (_tab == _Tab.stop) unawaited(HapticFeedback.mediumImpact());
      return true;
    } on AppFailure catch (f) {
      if (mounted) setState(() => _problem = f.message);
      return false;
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  // Time-lapse.

  int get _every => ref.keptNow('shoot.every', 5);
  int get _minutes => ref.keptNow('shoot.minutes', 30);

  Future<void> _begin() async {
    final roll = ref.read(timeLapseProvider);
    if (!_open || roll.making != null) return;
    if (roll.count > 0) await roll.clear();
    if (!mounted) return;
    // It keeps the phone working while the screen is off.
    if (!await ref.startRole(context, RoleId.shoot, const {'mode': 'lapse'}) || !mounted) return;
    setState(() {
      _running = DateTime.now();
      _made = null;
    });
    unawaited(_tick(0));
  }

  Future<void> _tick(int n) async {
    final began = _running;
    if (began == null || !mounted) return;
    final over = _minutes > 0 && DateTime.now().difference(began) >= Duration(minutes: _minutes);
    if (over) return _finish();
    if (n % 5 == 0) {
      final (level, charging) = await ref.read(shootBatteryProvider)();
      if (!mounted || _running == null) return;
      if (level <= 5 && !charging) {
        return _finish('The battery is nearly empty, so it ended early.');
      }
    }
    await _take(ref.read(timeLapseProvider));
    if (!mounted || _running == null) return;
    // By the clock, so that slow photos do not add up.
    final at = began.add(Duration(seconds: _every * (n + 1)));
    final wait = at.difference(DateTime.now());
    _next = Timer(wait.isNegative ? Duration.zero : wait, () => unawaited(_tick(n + 1)));
  }

  Future<void> _finish([String? why]) async {
    _next?.cancel();
    setState(() => _running = null);
    ref.stopRole(RoleId.shoot);
    // A photo that is being taken still belongs to this film.
    while (_busy) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
      if (!mounted) return;
    }
    await _make(ref.read(timeLapseProvider), 'Time-lapse', ref.keptNow('shoot.fps', 24), why);
  }

  Future<void> _make(FilmRoll roll, String name, int fps, [String? why]) async {
    if (roll.count == 0) return;
    setState(() {
      _made = null;
      _problem = null;
    });
    try {
      final got = await roll.make(fps: fps, name: name, keep: ref.keptNow('shoot.keep', false));
      if (!mounted) return;
      setState(() {
        final long = howLong(got.num0('secs').toDouble());
        final text = 'A film of $long is in Videos on ${ref.pcName}.';
        _made = (text: why == null ? text : '$why $text', path: got.str('path'));
      });
    } on AppFailure catch (f) {
      if (mounted) setState(() => _problem = f.message);
    }
  }

  // Remote.

  void _countDown() {
    if (_count != null || _busy || !_open) return;
    final from = ref.keptNow('shoot.count', 3);
    if (from == 0) return unawaited(_single());
    setState(() => _count = from);
    _counting = Timer.periodic(const Duration(seconds: 1), (t) {
      final left = _count! - 1;
      HapticFeedback.selectionClick().ignore();
      setState(() => _count = left == 0 ? null : left);
      if (left > 0) return;
      t.cancel();
      unawaited(_single());
    });
  }

  Future<void> _single() async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _problem = null;
      _made = null;
    });
    try {
      final photo = await _camera.shoot();
      unawaited(HapticFeedback.mediumImpact());
      if (mounted) setState(() => _photo = photo);
      final file = await sendFile(_core, photo);
      final got = await _core.ask('shoot.photo', {'file': file}, '', const Duration(seconds: 30));
      if (!mounted) return;
      setState(
        () => _made = (text: 'The photo is in Pictures on ${ref.pcName}.', path: got.str('path')),
      );
    } on AppFailure catch (f) {
      if (mounted) setState(() => _problem = f.message);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// The computer looks for an open hand, a few times a second.
  void _lookForHand() {
    _hand?.cancel();
    _hand = Timer(const Duration(milliseconds: 400), () async {
      if (!mounted || _tab != _Tab.remote) return;
      if (ref.keptNow('shoot.hand', false) && _count == null && !_busy && _open) {
        final g = await _camera.grey();
        if (g != null && mounted) {
          try {
            final v = await _core.ask('shoot.hand', {
              'grey': base64Encode(g.px),
              'w': g.w,
              'h': g.h,
            });
            if (v['up'] == true && mounted) _countDown();
          } on AppFailure catch (f) {
            if (f.code == FailureCode.notSupported && mounted) setState(() => _problem = f.message);
          }
        }
      }
      if (mounted) _lookForHand();
    });
  }

  @override
  Widget build(BuildContext context) {
    ref.watch(snapperProvider);
    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: PopScope(
        canPop: _running == null,
        onPopInvokedWithResult: (done, _) {
          if (!done) say(context, 'The time-lapse still runs. Stop it first.');
        },
        child: DimWhenIdle(
          on: _running != null,
          say: 'The time-lapse runs.',
          child: ListenableBuilder(
            listenable: Listenable.merge([
              ref.watch(stopMotionProvider),
              ref.watch(timeLapseProvider),
            ]),
            builder: (context, _) => _page(context),
          ),
        ),
      ),
    );
  }

  Widget _picture(BuildContext context) {
    final p = context.yf;
    final last = ref.read(stopMotionProvider).shots.lastOrNull;
    final ghost = ref.kept('shoot.ghost', 35.0);
    return Stack(
      fit: StackFit.expand,
      children: [
        ColoredBox(color: p.surface),
        if (_open)
          _camera.view()
        else
          Center(
            child: _problem == null
                ? const CircularProgressIndicator()
                : YfQuietButton(label: 'Try again', expand: false, onPage: true, onTap: _start),
          ),
        if (_open && _tab == _Tab.stop && last != null)
          IgnorePointer(
            child: Opacity(
              opacity: ghost / 100,
              child: Image.file(
                last.file,
                fit: BoxFit.cover,
                gaplessPlayback: true,
                cacheHeight: 1200,
                excludeFromSemantics: true,
              ),
            ),
          ),
        if (_count != null)
          Center(
            child: Semantics(
              liveRegion: true,
              child: Text(
                '$_count',
                style: YfType.display.copyWith(
                  color: p.ink,
                  fontSize: 120,
                  shadows: [Shadow(color: p.bg, blurRadius: 24)],
                ),
              ),
            ),
          ),
        if (_tab == _Tab.remote && ref.kept('shoot.hand', false) && _count == null)
          const Positioned(
            left: 12,
            top: 12,
            child: YfPill('Hold up an open hand', icon: Ph.hand, onPicture: true),
          ),
      ],
    );
  }

  String _filmText(FilmRoll roll, int fps) {
    if (roll.making case final int d) return 'Making the film, $d%';
    final n = roll.count;
    if (n == 0) return 'No frames yet.';
    final wait = roll.waiting > 2 ? ' ${roll.waiting} on their way.' : '';
    return '$n ${n == 1 ? 'frame' : 'frames'}, ${howLong(roll.seconds(fps))} so far.$wait';
  }

  List<Widget> _controls(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider) != null;
    Text soft(String s) => Text(s, style: YfType.small.copyWith(color: p.inkSoft));
    switch (_tab) {
      case _Tab.stop:
        final roll = ref.read(stopMotionProvider);
        final fps = ref.kept('shoot.speed', 12.0);
        return [
          LiveSlider(
            icon: Ph.stack,
            label: 'Ghost',
            value: ref.kept('shoot.ghost', 35.0),
            max: 80,
            onMoving: (v) => ref.keep('shoot.ghost', v),
            onChanged: (v) => ref.keep('shoot.ghost', v),
          ),
          LiveSlider(
            icon: Ph.filmStrip,
            label: 'Speed',
            value: fps,
            min: 1,
            max: 30,
            unit: 'fps',
            onChanged: (v) => ref.keep('shoot.speed', v.roundToDouble()),
          ),
          Row(
            spacing: YfSpace.m,
            children: [
              Expanded(child: soft(_filmText(roll, fps.round()))),
              if (roll.count > 0)
                InlineButton(
                  label: 'Make the film',
                  primary: true,
                  onTap: pc && roll.making == null
                      ? () => unawaited(_make(roll, 'Stop motion', fps.round()))
                      : null,
                ),
            ],
          ),
        ];
      case _Tab.lapse:
        final roll = ref.read(timeLapseProvider);
        final every = ref.kept('shoot.every', 5);
        final minutes = ref.kept('shoot.minutes', 30);
        final fps = ref.kept('shoot.fps', 24);
        if (_running != null || roll.making != null) {
          final gone = _running == null ? null : DateTime.now().difference(_running!);
          return [
            soft(_filmText(roll, fps)),
            if (gone != null && minutes > 0)
              soft(
                'Ends by itself in ${howLong((minutes * 60 - gone.inSeconds).clamp(0, 1 << 30).toDouble())}.',
              ),
          ];
        }
        final n = minutes * 60 ~/ every;
        Widget choose(String title, List<YfChoice<int>> all, int now, String key) => Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: YfSpace.s,
          children: [
            Text(title, style: YfType.strong.copyWith(color: p.ink)),
            YfChips(choices: all, value: now, inCard: true, onChanged: (v) => ref.keep(key, v)),
          ],
        );
        return [
          choose(
            'A photo every',
            const [
              YfChoice(1, '1 s'),
              YfChoice(2, '2 s'),
              YfChoice(5, '5 s'),
              YfChoice(10, '10 s'),
              YfChoice(30, '30 s'),
              YfChoice(60, '1 min'),
            ],
            every,
            'shoot.every',
          ),
          choose(
            'For',
            const [
              YfChoice(10, '10 min'),
              YfChoice(30, '30 min'),
              YfChoice(60, '1 h'),
              YfChoice(180, '3 h'),
              YfChoice(480, '8 h'),
              YfChoice(0, 'Until I stop'),
            ],
            minutes,
            'shoot.minutes',
          ),
          soft(
            minutes == 0
                ? 'Every ${howLong((every * fps).toDouble())} become one second of film.'
                : '$n photos become a film of ${howLong(n / fps)}.',
          ),
        ];
      case _Tab.remote:
        return [
          Row(
            spacing: YfSpace.m,
            children: [
              const YfBadge(Ph.timer),
              Expanded(
                child: YfChips(
                  inCard: true,
                  choices: const [YfChoice(0, 'At once'), YfChoice(3, '3 s'), YfChoice(10, '10 s')],
                  value: ref.kept('shoot.count', 3),
                  onChanged: (v) => ref.keep('shoot.count', v),
                ),
              ),
            ],
          ),
          YfSwitchRow(
            icon: Ph.hand,
            title: 'A raised hand takes it',
            detail: 'Your computer looks for an open hand',
            value: ref.kept('shoot.hand', false),
            onChanged: (v) => ref.keep('shoot.hand', v),
          ),
          soft('The volume keys and your computer take the photo too.'),
        ];
    }
  }

  Widget _page(BuildContext context) {
    final p = context.yf;
    final roll = ref.read(stopMotionProvider);
    final running = _running != null;
    final pc = ref.watch(reachableProvider) != null;
    final making = ref.read(timeLapseProvider).making != null || roll.making != null;
    final can = _open && !making && (_tab == _Tab.stop || running || pc);
    final (left, right) = switch (_tab) {
      _Tab.stop => (
        _Side(
          icon: Ph.images,
          label: 'Photos so far',
          onTap: () =>
              unawaited(showFilmRoll(context, roll, ref.keptNow('shoot.speed', 12.0).round())),
        ),
        _Side(
          icon: Ph.arrowCounterClockwise,
          label: 'Take the last one back',
          onTap: roll.count == 0 || making ? null : roll.removeLast,
        ),
      ),
      _ => (
        _photo == null || _tab == _Tab.lapse
            ? const SizedBox.square(dimension: 56)
            : ClipOval(
                child: Image.memory(
                  _photo!,
                  width: 56,
                  height: 56,
                  cacheWidth: 168,
                  fit: BoxFit.cover,
                  semanticLabel: 'The last photo',
                ),
              ),
        _Side(
          icon: Ph.cameraRotate,
          label: _front ? 'Back camera' : 'Front camera',
          onTap: running
              ? null
              : () {
                  _front = !_front;
                  unawaited(_start());
                },
        ),
      ),
    };
    final made = _made;
    return YfPage(
      title: 'Shoot',
      actions: [if (running) const YfLive('Running')],
      bottom: Row(
        mainAxisAlignment: MainAxisAlignment.spaceEvenly,
        children: [
          left,
          Semantics(
            button: true,
            label: switch (_tab) {
              _Tab.lapse => running ? 'Stop the time-lapse' : 'Start the time-lapse',
              _ => 'Take a photo',
            },
            child: GestureDetector(
              onTap: can ? _shutter : null,
              child: Container(
                width: 84,
                height: 84,
                decoration: BoxDecoration(
                  shape: BoxShape.circle,
                  color: can ? p.accent : p.line,
                  border: Border.all(color: p.line, width: 6),
                ),
                child: _tab == _Tab.lapse
                    ? Icon(running ? PhFill.stop : PhFill.record, color: p.onAccent, size: 30)
                    : null,
              ),
            ),
          ),
          right,
        ],
      ),
      children: [
        YfSegmented(
          values: _Tab.values,
          labels: const ['Time-lapse', 'Stop motion', 'Remote'],
          value: _tab,
          onChanged: _go,
        ),
        ClipRRect(
          borderRadius: BorderRadius.circular(YfRadii.picture),
          child: SizedBox(
            height: clampDouble(MediaQuery.sizeOf(context).height * .47, 220, 520),
            child: _picture(context),
          ),
        ),
        if (_problem != null || made != null || (!pc && _tab != _Tab.stop))
          Semantics(
            liveRegion: true,
            child: Text(
              _problem ?? made?.text ?? 'Your computer is not connected. It keeps the photos.',
              style: YfType.body.copyWith(color: made == null || _problem != null ? p.warn : p.ink),
            ),
          ),
        if (made != null && _problem == null)
          YfQuietButton(
            label: 'Open it on ${ref.pcName}',
            icon: Ph.play,
            onPage: true,
            onTap: () =>
                unawaited(tryIt(context, () => _core.ask('shoot.open', {'path': made.path}))),
          ),
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: YfSpace.m,
            children: _controls(context),
          ),
        ),
        if (_tab != _Tab.remote && !running)
          YfCard.rows([
            YfSwitchRow(
              icon: Ph.images,
              title: 'Keep the single photos',
              detail: 'In Pictures, beside the film',
              value: ref.kept('shoot.keep', false),
              onChanged: (v) => ref.keep('shoot.keep', v),
            ),
          ]),
      ],
    );
  }
}

class _Side extends StatelessWidget {
  const _Side({required this.icon, required this.label, this.onTap});

  final IconData icon;
  final String label;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) =>
      YfIconButton(icon: icon, label: label, size: 56, color: context.yf.surface, onTap: onTap);
}

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:path_provider/path_provider.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/screen_parts.dart';
import 'package:yfph/ui/wall_parts.dart';
import 'package:yfph/ui/parts.dart';

/// Photos of the person that stay on this phone, for the frame.
class OwnPhotos {
  static Future<Directory> _dir() async {
    final d = Directory('${(await getApplicationSupportDirectory()).path}/frame');
    return d.create(recursive: true);
  }

  static Future<List<File>> all() async {
    try {
      final d = await _dir();
      return [
        await for (final f in d.list())
          if (f is File) f,
      ];
    } catch (_) {
      return const [];
    }
  }

  static Future<void> add(String name, Uint8List bytes) async {
    final d = await _dir();
    final end = name.contains('.') ? name.split('.').last : 'jpg';
    await File('${d.path}/${DateTime.now().microsecondsSinceEpoch}.$end').writeAsBytes(bytes);
  }

  static Future<void> clear() async => (await _dir()).delete(recursive: true);
}

/// One photo after the other.
class PhotoFrame extends ConsumerStatefulWidget {
  const PhotoFrame({super.key, this.every, this.dark = false});

  /// How long each stays. Null keeps the first one, for the small picture on the page.
  final Duration? every;

  /// The room is dark, so there is nothing to see and nothing to fetch.
  final bool dark;

  @override
  ConsumerState<PhotoFrame> createState() => _PhotoFrameState();
}

class _PhotoFrameState extends ConsumerState<PhotoFrame> {
  Timer? _next;
  ImageProvider? _photo;
  String? _problem;
  int _n = 0;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => unawaited(_load()));
  }

  @override
  void didUpdateWidget(PhotoFrame old) {
    super.didUpdateWidget(old);
    if (old.dark && !widget.dark) unawaited(_load());
  }

  @override
  void dispose() {
    _next?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    _next?.cancel();
    if (!mounted || widget.dark) return;
    final fromPc = ref.keptNow('frame.pc', true);
    final page = MediaQuery.sizeOf(context) * MediaQuery.devicePixelRatioOf(context);
    ImageProvider? photo;
    String? problem;
    try {
      if (fromPc) {
        final v = await ref.read(coreProvider).ask('photos.next', {
          'w': page.width.round(),
          'h': page.height.round(),
        });
        photo = v.str('jpg').isEmpty ? null : MemoryImage(base64Decode(v.str('jpg')));
      } else {
        final own = await OwnPhotos.all();
        if (own.isEmpty) problem = 'Choose photos on this phone first.';
        if (own.isNotEmpty) photo = FileImage(own[(_n + math.Random().nextInt(3)) % own.length]);
      }
    } on AppFailure catch (f) {
      problem = f.message;
    }
    if (!mounted) return;
    if (photo != null) {
      // So that the change is soft, and not first empty.
      await precacheImage(photo, context, onError: (_, _) => photo = null);
      if (!mounted) return;
    }
    setState(() {
      _n++;
      // While the computer sleeps, the last photo stays.
      _photo = photo ?? _photo;
      _problem = problem;
    });
    final every = widget.every;
    if (every != null) _next = Timer(problem == null ? every : const Duration(seconds: 30), _load);
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final photo = _photo;
    if (photo == null) {
      return ref.watch(coreProvider) is FakeCore && _problem == null
          ? const BeachPicture()
          : ColoredBox(
              color: p.raised,
              child: Center(
                child: Padding(
                  padding: const EdgeInsets.all(YfSpace.xl),
                  child: Text(
                    _problem ?? 'Fetching a photo',
                    textAlign: TextAlign.center,
                    style: YfType.body.copyWith(color: p.inkSoft),
                  ),
                ),
              ),
            );
    }
    return AnimatedSwitcher(
      duration: context.yfCalm ? Duration.zero : const Duration(milliseconds: 900),
      child: Image(
        key: ValueKey(_n),
        image: photo,
        fit: BoxFit.cover,
        width: double.infinity,
        height: double.infinity,
        semanticLabel: 'A photo',
      ),
    );
  }
}

/// Follows the light of the room, on phones that measure it for apps.
class RoomLight extends ConsumerStatefulWidget {
  const RoomLight({super.key, required this.builder});

  /// `dark` is true after the room was dark for some seconds.
  final Widget Function(BuildContext context, bool dark) builder;

  @override
  ConsumerState<RoomLight> createState() => _RoomLightState();
}

class _RoomLightState extends ConsumerState<RoomLight> {
  StreamSubscription<Object?>? _sub;
  Timer? _sure;
  bool _dark = false;

  /// Lux. A lamp in the next room is brighter.
  static const _night = 2.0;
  static const _day = 6.0;

  @override
  void initState() {
    super.initState();
    unawaited(PhoneSystem.instance.call<void>('light', true));
    _sub = PhoneSystem.instance.on('light').listen((v) {
      final lux = v is num ? v.toDouble() : _day;
      if (lux < _night && !_dark) {
        _sure ??= Timer(const Duration(seconds: 6), () => _set(true));
      } else if (lux > _night) {
        _sure?.cancel();
        _sure = null;
        if (lux > _day && _dark) _set(false);
      }
    });
  }

  void _set(bool dark) {
    _sure = null;
    if (mounted) setState(() => _dark = dark);
  }

  @override
  void dispose() {
    unawaited(PhoneSystem.instance.call<void>('light', false));
    unawaited(_sub?.cancel());
    _sure?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.builder(context, _dark);
}

const _days = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
const _months = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
];

String clockText(DateTime t, {required bool day24}) {
  final m = t.minute.toString().padLeft(2, '0');
  return day24 ? '${t.hour}:$m' : '${t.hour % 12 == 0 ? 12 : t.hour % 12}:$m';
}

/// When something is, seen from [now]: `at 14:30`, `tomorrow at 9:00`, `on Friday`.
String whenText(DateTime at, DateTime now, {required bool allDay, required bool day24}) {
  final days = DateTime(
    at.year,
    at.month,
    at.day,
  ).difference(DateTime(now.year, now.month, now.day));
  final d = (days.inHours / 24).round();
  final clock = allDay ? '' : 'at ${clockText(at, day24: day24)}${_half(at, day24)}';
  if (!allDay && !at.isAfter(now)) return 'now';
  final day = switch (d) {
    <= 0 => allDay ? 'today' : '',
    1 => 'tomorrow',
    < 7 => 'on ${_days[at.weekday - 1]}',
    _ => 'on ${_months[at.month - 1]} ${at.day}',
  };
  return [day, clock].where((s) => s.isNotEmpty).join(' ');
}

String _half(DateTime t, bool day24) => day24
    ? ''
    : t.hour < 12
    ? ' am'
    : ' pm';

/// The clock, with the day, what comes next, and how warm the computer is.
class ShelfClock extends ConsumerStatefulWidget {
  const ShelfClock({super.key, this.now});

  /// Tests give their own time.
  final DateTime Function()? now;

  @override
  ConsumerState<ShelfClock> createState() => _ShelfClockState();
}

class _ShelfClockState extends ConsumerState<ShelfClock> {
  Timer? _tick;

  DateTime get _now => (widget.now ?? DateTime.now)();

  @override
  void initState() {
    super.initState();
    _wait();
  }

  void _wait() {
    final t = _now;
    _tick = Timer(Duration(milliseconds: 60000 - (t.second * 1000 + t.millisecond) + 20), () {
      if (!mounted) return;
      setState(() {});
      _wait();
    });
  }

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final night = YfBrand.yfph.dark;
    final t = _now;
    final day24 = MediaQuery.alwaysUse24HourFormatOf(context);
    final event = ref.kept('clock.event', true) ? ref.watch(topicProvider('agenda')) : null;
    final stats = ref.kept('clock.temp', true) ? ref.watch(topicProvider('stats')) : null;
    final next = event?.str('title') ?? '';
    final at = DateTime.fromMillisecondsSinceEpoch((event?.num0('at') ?? 0).round());
    final lines = [
      '${_days[t.weekday - 1]}, ${_months[t.month - 1]} ${t.day}',
      if (next.isNotEmpty)
        '$next ${whenText(at, t, allDay: event!.yes('all_day'), day24: day24)}'.trim(),
      if (stats != null && stats.num0('temp') > 0) '${ref.pcName} ${stats.num0('temp').round()}°',
    ];
    // Moves a little with every minute, so that nothing burns into the screen.
    final drift = Alignment(((t.minute % 5) - 2) * 0.03, ((t.minute % 7) - 3) * 0.02);
    return ColoredBox(
      color: YfSwatch.night.color,
      child: Align(
        alignment: drift,
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.xl),
          child: FittedBox(
            fit: BoxFit.scaleDown,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Semantics(
                  label: 'It is ${clockText(t, day24: day24)}',
                  excludeSemantics: true,
                  child: SizedBox(
                    height: 150,
                    child: FittedBox(
                      child: Text(
                        clockText(t, day24: day24),
                        textScaler: TextScaler.noScaling,
                        style: YfType.big.copyWith(
                          color: YfSwatch.night.on,
                          fontFeatures: const [FontFeature.tabularFigures()],
                        ),
                      ),
                    ),
                  ),
                ),
                for (final (i, l) in lines.indexed)
                  Padding(
                    padding: const EdgeInsets.only(top: YfSpace.xs),
                    child: ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 420),
                      child: Text(
                        l,
                        textAlign: TextAlign.center,
                        maxLines: 2,
                        overflow: TextOverflow.ellipsis,
                        style: (i == 0 ? YfType.title : YfType.body).copyWith(
                          color: i == 0 ? night.ink : night.inkSoft,
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

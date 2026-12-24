import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/services.dart' show HapticFeedback;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:sensors_plus/sensors_plus.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/phone_system.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/core/wake.dart';
import 'package:yfph/desk/board/pc_board_screen.dart';
import 'package:yfph/ui/kept.dart';
import 'package:yfph/ui/topic.dart';

/// What runs behind every page: messages at the bottom, the heat warning, locking the computer when
/// its person walks away, and waking it when they are back home.
class Duties extends ConsumerStatefulWidget {
  const Duties({
    super.key,
    required this.messenger,
    required this.child,
    this.motion,
    this.open,
    this.navigator,
    this.seen,
  });

  /// Whether somebody can see the window of this computer. Null: always.
  final bool Function()? seen;

  final GlobalKey<ScaffoldMessengerState> messenger;
  final Widget child;

  /// Where sheets open.
  final GlobalKey<NavigatorState>? navigator;

  /// Goes to a page that another device asks for. An empty one closes that page again.
  final void Function(String page)? open;

  /// The pages a computer may open here. All of them only show something or wait for a finger.
  static const mayOpen = {
    'extended',
    'wall',
    'remote',
    'stream',
    'draw',
    'prompter',
    'touchpad',
    'keyboard',
    'deck',
    'slides',
    'gamepad',
    'wheel',
    'jog',
    'scan',
  };

  /// How hard the phone moves, without gravity. Tests give their own.
  final Stream<double>? motion;

  @override
  ConsumerState<Duties> createState() => _DutiesState();
}

class _DutiesState extends ConsumerState<Duties> with WidgetsBindingObserver {
  late final CoreApi _core = ref.read(coreProvider);
  final _subs = <StreamSubscription<Object?>>[];
  StreamSubscription<double>? _motion;
  final _steps = StepCounter();
  String? _linked;
  final _alerts = <String>{};

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _subs.addAll([
      _core.events.listen((e) {
        if (e case ToastEvent(:final String message) when message.isNotEmpty) _say(message);
      }),
      _core.told('stats.hot').listen((e) {
        final pc = _core.now.devices.where((d) => d.id == _linked).firstOrNull;
        _say(
          '${pc?.name ?? 'Your computer'} is at ${e.v.num0('temp').round()}°. Give it some air.',
        );
      }),
      _core.told('power').listen((e) {
        final id = _linked;
        if (id == null) return;
        Wake.of(_core).learn(id, e.v['macs'], [
          for (final a in e.v['at'] as List<Object?>? ?? const <Object?>[]) '$a',
        ]);
      }),
      _core.told('watch.alert').listen(_onAlert),
      _core.told('plugins').listen((e) {
        if (e.v.containsKey('q')) return;
        // Written down only when it changed, because it goes to the disk.
        if (jsonEncode(_core.now.settings['brought']) != jsonEncode(e.v)) ref.keep('brought', e.v);
        _listenForTags(e.v['tags'] == true);
        _ruleWalk = e.v['walk'] == true;
        _onState(_core.now);
      }),
      if (_core.now.me.kind.isComputer)
        _core.states.map((s) => s.me.id).distinct().listen((_) => _core.hint('plugins')),
      if (_core.now.me.kind.isPhone) ...[
        _core.told('say').listen((e) {
          final s = e.v.str('s');
          _say(s);
          unawaited(PhoneSystem.instance.call<void>('nudge', {'title': 'yfph', 'text': s}));
        }),
        // The computer has a page for these, too.
        _core.told('touchpad.feel').listen((e) {
          final patch = {...e.v}..remove('q');
          if (patch.isNotEmpty) ref.setRole(RoleId.touchpad, patch);
          final now = ref.roleNow(RoleId.touchpad);
          _core.hint('touchpad.feel', {
            'q': e.v['q'],
            'speed': now.num0('speed', 1),
            'scroll': now.num0('scroll', 1),
            'natural': now.yes('natural', or: true),
          }, e.from);
        }),
        _core.told('quiet').listen((e) => unawaited(_quiet(e.v['on'] == true))),
        PhoneSystem.instance.on('tag').listen((id) {
          if (id is String) unawaited(_tag(id));
        }),
      ],
      _core.told('prompter').listen((e) {
        if (e.v['text'] case final String text when _core.now.me.kind.isPhone) {
          ref.keep('prompter.text', text);
        }
      }),
      _core.told('page.open').listen((e) {
        final page = e.v.str('page');
        final seen = WidgetsBinding.instance.lifecycleState ?? AppLifecycleState.resumed;
        final can =
            _core.now.me.kind.isPhone &&
            Duties.mayOpen.contains(page) &&
            seen == AppLifecycleState.resumed;
        if (can) widget.open?.call(page);
        _core.hint('page.open', {'q': e.v['q'], 'shown': can}, e.from);
      }),
      if (_core.now.me.kind.isPhone)
        _core.events.listen((e) {
          if (e is RingRequest) unawaited(_ring());
        }),
      if (_core.now.me.kind.isComputer)
        _core.told('board').listen((e) {
          final board = ref.read(pcBoardProvider);
          if (e.v['do'] == 'close') {
            widget.open?.call('');
          } else {
            board.apply(e.v);
            if (e.v['do'] == 'open') widget.open?.call('desk/board');
          }
        }),
      _core.states.listen(_onState),
    ]);
    _onState(_core.now);
    WidgetsBinding.instance.addPostFrameCallback((_) => _wakeAtHome());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    for (final s in _subs) {
      unawaited(s.cancel());
    }
    unawaited(_motion?.cancel());
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) _wakeAtHome();
  }

  /// An automation of the computer waits for a walk.
  bool _ruleWalk = false;

  /// Only while an automation waits for one, because the phone beeps at every tag then.
  void _listenForTags(bool on) {
    if (_core.now.me.kind != DeviceKind.android) return;
    unawaited(PhoneSystem.instance.call<String>('tags', {'on': on}));
  }

  Future<void> _tag(String id) async {
    // yfph was opened by the tag, and the computer is found a moment later.
    for (var i = 0; i < 20 && _linked == null; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 500));
    }
    if (!mounted) return;
    if (_linked == null) return _say('Your computer is not connected, so the tag does nothing.');
    try {
      final v = await _core.ask('auto.tag', {'id': id});
      if (v['known'] != true) _say('No automation waits for this tag.');
    } on AppFailure catch (f) {
      _say(f.message);
    }
  }

  /// Do not disturb, because an automation or a button asked for it.
  Future<void> _quiet(bool on) async {
    if (_core.now.me.kind != DeviceKind.android) {
      return _say('An iPhone lets no app turn on its Focus. Add yfph to a Focus in Settings.');
    }
    final ok = await PhoneSystem.instance.call<bool>('quiet', on);
    if (ok != false || !mounted) return;
    widget.messenger.currentState
      ?..hideCurrentSnackBar()
      ..showSnackBar(
        SnackBar(
          content: const Text('Allow yfph to turn on Do not disturb.'),
          duration: const Duration(seconds: 8),
          action: SnackBarAction(
            label: 'Allow',
            onPressed: () => unawaited(PhoneSystem.instance.call<void>('settings', 'quiet')),
          ),
        ),
      );
  }

  bool _ringing = false;

  /// Somebody looks for this phone.
  Future<void> _ring() async {
    final context = widget.navigator?.currentContext;
    if (_ringing || context == null) return;
    _ringing = true;
    unawaited(PhoneSystem.instance.call<void>('ring', true));
    // Nobody may be near.
    final enough = Timer(const Duration(minutes: 1), () {
      unawaited(PhoneSystem.instance.call<void>('ring', false));
    });
    await showYfSheet<void>(
      context,
      builder: (context) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('Here I am', style: YfType.heading.copyWith(color: context.yf.ink)),
          Text(
            'Your computer rings this phone.',
            style: YfType.body.copyWith(color: context.yf.inkSoft),
          ),
          YfPrimaryButton(
            label: 'Found it',
            icon: Ph.check,
            onTap: () => Navigator.of(context).pop(),
          ),
        ],
      ),
    );
    enough.cancel();
    _ringing = false;
    unawaited(PhoneSystem.instance.call<void>('ring', false));
  }

  /// Another phone watches a room, and something happened there.
  void _onAlert(ToldEvent e) {
    // After a broken link the computer says it again, to be sure.
    final id = e.v.str('id');
    if (id.isNotEmpty && !_alerts.add(id)) return;
    final text = '${e.v.str('name')}: ${e.v.str('what')}';
    if (_core.now.me.kind.isPhone) {
      unawaited(
        PhoneSystem.instance.call<void>('nudge', {
          'title': e.v.str('name'),
          'text': e.v.str('what'),
        }),
      );
      HapticFeedback.heavyImpact().ignore();
    }
    _outside(e.v.str('name'), e.v.str('what'));
    widget.messenger.currentState
      ?..hideCurrentSnackBar()
      ..showSnackBar(
        SnackBar(
          content: Text(text),
          duration: const Duration(seconds: 8),
          action: _core.now.me.kind.isPhone && widget.open != null
              ? SnackBarAction(label: 'Look', onPressed: () => widget.open?.call('watch'))
              : null,
        ),
      );
  }

  void _say(String text) {
    _outside('yfph', text);
    widget.messenger.currentState
      ?..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text)));
  }

  /// A notification of the computer, while its window is closed.
  void _outside(String title, String text) {
    if (_core.now.me.kind.isPhone || (widget.seen?.call() ?? true)) return;
    _core.hint('notify', {'title': title, 'text': text});
  }

  void _onState(CoreState s) {
    if (!s.me.kind.isPhone) return;
    final now = ref.read(reachableProvider);
    if (now != _linked) {
      _linked = now;
      if (now != null) {
        if (s.settings['stats.warn'] != false) _core.hint('stats.warn', {'above': 85});
        _core.hint('plugins');
        // One answer is enough to learn how to wake it later.
        _core
          ..hint('power', {'on': true})
          ..hint('power', {'on': false});
      }
    }
    final wants = now != null && (_ruleWalk || s.settings['walk_lock'] == true);
    if (wants && _motion == null) {
      _steps.reset();
      _motion = (widget.motion ?? _moves()).listen((g) {
        if (!_steps.feed(g, DateTime.now())) return;
        if (_ruleWalk) _core.hint('auto.walk');
        if (_core.now.settings['walk_lock'] == true) _core.hint('power.do', {'do': 'lock'});
      }, onError: (Object _) {});
    } else if (!wants && _motion != null) {
      unawaited(_motion?.cancel());
      _motion = null;
    }
  }

  static Stream<double> _moves() =>
      userAccelerometerEventStream(samplingPeriod: SensorInterval.uiInterval)
          .map((e) => math.sqrt(e.x * e.x + e.y * e.y + e.z * e.z));

  void _wakeAtHome() {
    final s = _core.now;
    if (!s.me.kind.isPhone || s.settings['wake_home'] != true) return;
    if (ref.read(reachableProvider) != null) return;
    unawaited(Wake.of(_core).now());
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

/// Counts steps of a walk. A phone that is only picked up or turned does not count.
class StepCounter {
  static const _walk = 10;
  static const _hard = 1.6;
  static const _soft = 0.9;

  final _times = <DateTime>[];
  bool _high = false;
  bool _told = false;

  void reset() {
    _times.clear();
    _high = false;
    _told = false;
  }

  /// True once, when a walk of ten steps was made.
  bool feed(double g, DateTime at) {
    if (g < _soft) {
      _high = false;
    } else if (g > _hard && !_high) {
      _high = true;
      final gap = _times.isEmpty ? null : at.difference(_times.last);
      if (gap != null && gap < const Duration(milliseconds: 280)) return false;
      if (gap != null && gap > const Duration(milliseconds: 1300)) {
        _times.clear();
        _told = false;
      }
      _times.add(at);
      if (_times.length >= _walk && !_told) return _told = true;
    }
    return false;
  }
}

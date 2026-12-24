import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// What the pages remember when the app closes, by name.
final keptProvider = Provider<Map<String, Object?>>((ref) {
  final core = ref.watch(coreProvider);
  return ref.watch(stateProvider).value?.settings ?? core.now.settings;
});

T _as<T>(Object? v, T fallback) => switch (v) {
  // Not the same as "nothing chosen" where a page allows that.
  null => fallback,
  final T t => t,
  final num n when fallback is double => n.toDouble() as T,
  final num n when fallback is int => n.toInt() as T,
  _ => fallback,
};

extension Kept on WidgetRef {
  T kept<T>(String key, T fallback) => _as(watch(keptProvider.select((s) => s[key])), fallback);

  T keptNow<T>(String key, T fallback) => _as(read(coreProvider).now.settings[key], fallback);

  void keep(String key, Object? value) =>
      unawaited(read(coreProvider).run(SaveSettings({key: value})).catchError((Object _) {}));

  /// The state right now, and again on every change.
  CoreState get live => watch(stateProvider).value ?? watch(coreProvider).now;

  /// The settings of this phone's own role: those of now, or the ones it had last time.
  Map<String, Object?> roleSettings(RoleId r) => {
    ...kept<Map<String, Object?>>('role.${r.wire}', const {}),
    ...myRole(r).settings,
  };

  /// The same without listening, for what happens on a tap.
  Map<String, Object?> roleNow(RoleId r) {
    final s = read(coreProvider).now;
    return {
      ...keptNow<Map<String, Object?>>('role.${r.wire}', const {}),
      ...?s.roles[s.me.id]?[r]?.settings,
    };
  }

  /// Changes settings of this phone's own role. They are kept for the next time, and change at once
  /// what is on.
  void setRole(RoleId r, Map<String, Object?> patch) {
    final core = read(coreProvider);
    final me = core.now.me.id;
    final now = core.now.roles[me]?[r];
    final live = const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(now?.run);
    keep('role.${r.wire}', {
      ...keptNow<Map<String, Object?>>('role.${r.wire}', const {}),
      ...patch,
    });
    if (live) unawaited(core.run(ChangeRole(me, r, patch)).catchError((Object _) {}));
  }

  /// Starts this phone's own role the way it was last time.
  Future<bool> startRole(BuildContext context, RoleId r, [Map<String, Object?> patch = const {}]) {
    final core = read(coreProvider);
    return tryIt(
      context,
      () => core.run(
        StartRole(core.now.me.id, r, {
          ...keptNow<Map<String, Object?>>('role.${r.wire}', const {}),
          ...patch,
        }),
      ),
    );
  }

  void stopRole(RoleId r) {
    final core = read(coreProvider);
    unawaited(core.run(StopRole(core.now.me.id, r)).catchError((Object _) {}));
  }

  /// This phone's own role.
  RoleStatus myRole(RoleId r) {
    final s = live;
    return s.roles[s.me.id]?[r] ?? const RoleStatus(run: RoleRun.off);
  }
}

/// A slider that follows the finger at once and saves when it is let go.
class LiveSlider extends StatefulWidget {
  const LiveSlider({
    super.key,
    required this.label,
    required this.value,
    required this.onChanged,
    this.onMoving,
    this.icon,
    this.min = 0,
    this.max = 100,
    this.unit = '%',
    this.labelWidth = 92,
  });

  final String label;
  final double value;

  /// Called once, when the finger is lifted.
  final ValueChanged<double> onChanged;

  /// Called while it moves, at most twenty times a second.
  final ValueChanged<double>? onMoving;
  final IconData? icon;
  final double min;
  final double max;
  final String unit;
  final double labelWidth;

  @override
  State<LiveSlider> createState() => _LiveSliderState();
}

class _LiveSliderState extends State<LiveSlider> {
  double? _moving;
  Timer? _gap;

  @override
  void didUpdateWidget(LiveSlider old) {
    super.didUpdateWidget(old);
    if (old.value != widget.value && _gap == null) _moving = null;
  }

  @override
  void dispose() {
    _gap?.cancel();
    super.dispose();
  }

  void _move(double v) {
    setState(() => _moving = v);
    final tell = widget.onMoving;
    if (tell == null || (_gap?.isActive ?? false)) return;
    tell(v);
    _gap = Timer(const Duration(milliseconds: 50), () {
      if (_moving != null && _moving != v) tell(_moving!);
    });
  }

  @override
  Widget build(BuildContext context) => YfSliderRow(
    label: widget.label,
    icon: widget.icon,
    min: widget.min,
    max: widget.max,
    unit: widget.unit,
    labelWidth: widget.labelWidth,
    value: (_moving ?? widget.value).clamp(widget.min, widget.max),
    onChanged: _move,
    onChangeEnd: (v) {
      _gap?.cancel();
      _gap = null;
      setState(() => _moving = v);
      widget.onChanged(v);
    },
  );
}

/// Runs something and shows a plain message when it does not work.
Future<bool> tryIt(BuildContext context, Future<void> Function() work) async {
  final say = ScaffoldMessenger.maybeOf(context);
  try {
    await work();
    return true;
  } on AppFailure catch (f) {
    say
      ?..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(f.message)));
    return false;
  }
}

/// A short message at the bottom.
void say(BuildContext context, String text) => ScaffoldMessenger.of(context)
  ..hideCurrentSnackBar()
  ..showSnackBar(SnackBar(content: Text(text)));

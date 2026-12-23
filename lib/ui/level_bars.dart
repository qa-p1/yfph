import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// How loud a role is right now, as bars that move from right to left.
class LevelBars extends ConsumerStatefulWidget {
  const LevelBars({
    super.key,
    required this.role,
    this.silent = false,
    this.height = 44,
    this.builder,
  });

  final RoleId role;

  /// Flat bars, because nothing is sent.
  final bool silent;
  final double height;

  /// Puts more around the bars, with the loudest value of the last second.
  final Widget Function(BuildContext context, Widget bars, double loud)? builder;

  @override
  ConsumerState<LevelBars> createState() => _LevelBarsState();
}

class _LevelBarsState extends ConsumerState<LevelBars> {
  static const _count = 28;
  var _bars = List<double>.filled(_count, 0);
  StreamSubscription<List<double>>? _sub;
  Timer? _still;

  @override
  void initState() {
    super.initState();
    _sub = ref.read(coreProvider).levels(widget.role).listen(_add);
  }

  void _add(List<double> v) {
    if (!mounted) return;
    // Bars that stop coming go flat, instead of standing still at the last sound.
    _still?.cancel();
    _still = Timer(const Duration(milliseconds: 600), () {
      if (mounted) setState(() => _bars = List.filled(_count, 0));
    });
    setState(() {
      final all = [..._bars, ...v];
      _bars = all.sublist(all.length - _count);
    });
  }

  @override
  void dispose() {
    _still?.cancel();
    unawaited(_sub?.cancel());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final shown = widget.silent ? List<double>.filled(_count, 0) : _bars;
    final bars = ExcludeSemantics(
      child: YfMeter(levels: [for (final b in shown) b.clamp(0.04, 1.0)], height: widget.height),
    );
    final loud = shown.sublist(_count - 14).fold(0.0, (a, b) => a > b ? a : b);
    return widget.builder?.call(context, bars, loud) ?? bars;
  }
}

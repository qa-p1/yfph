import 'dart:math' as math;

import 'package:flutter/gestures.dart';
import 'package:flutter/semantics.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';

/// Where a screen stands next to another one.
enum Side {
  left('Left'),
  right('Right'),
  above('Above'),
  below('Below');

  const Side(this.label);
  final String label;

  static Side of(Object? v) => values.firstWhere((s) => s.name == v, orElse: () => right);
}

/// One screen on the desk.
@immutable
class DeskScreen {
  const DeskScreen({
    required this.id,
    required this.name,
    this.detail = '',
    this.at,
    this.size = Size.zero,
    this.side = Side.right,
    this.beside = '',
    this.picture,
  });

  final String id;
  final String name;
  final String detail;

  /// Where a fixed screen is on the desktop. Null: this one can be dragged.
  final Rect? at;

  /// How large one that can be dragged is, in the same units.
  final Size size;
  final Side side;
  final String beside;
  final Widget? picture;
}

/// Screens drawn to scale. The movable ones snap to a side of the nearest fixed one.
class DeskMap extends StatefulWidget {
  const DeskMap({super.key, required this.screens, required this.onMoved, this.height = 210});

  final List<DeskScreen> screens;
  final void Function(String id, String beside, Side side) onMoved;
  final double height;

  /// Where every screen is, by its id.
  static Map<String, Rect> layout(List<DeskScreen> screens) {
    final fixed = {
      for (final s in screens)
        if (s.at != null) s.id: s.at!,
    };
    if (fixed.isEmpty) return {};
    final out = {...fixed};
    for (final s in screens) {
      if (s.at != null) continue;
      final by = fixed[s.beside] ?? fixed.values.first;
      final z = s.size;
      var r = switch (s.side) {
        Side.left => Rect.fromLTWH(by.left - z.width, by.bottom - z.height, z.width, z.height),
        Side.right => Rect.fromLTWH(by.right, by.bottom - z.height, z.width, z.height),
        Side.above => Rect.fromLTWH(
          by.center.dx - z.width / 2,
          by.top - z.height,
          z.width,
          z.height,
        ),
        Side.below => Rect.fromLTWH(by.center.dx - z.width / 2, by.bottom, z.width, z.height),
      };
      // Behind whatever already stands there.
      for (var i = 0; i < 16; i++) {
        final hit = out.values.where((o) => o.deflate(1).overlaps(r)).firstOrNull;
        if (hit == null) break;
        r = switch (s.side) {
          Side.left => r.translate(hit.left - r.right, 0),
          Side.right => r.translate(hit.right - r.left, 0),
          Side.above => r.translate(0, hit.top - r.bottom),
          Side.below => r.translate(0, hit.bottom - r.top),
        };
      }
      out[s.id] = r;
    }
    return out;
  }

  /// The side of the nearest fixed screen that [p] is closest to.
  static (String, Side)? snap(Map<String, Rect> fixed, Offset p) {
    (String, Side)? best;
    var least = double.infinity;
    for (final MapEntry(:key, value: r) in fixed.entries) {
      for (final (side, at) in [
        (Side.left, r.centerLeft),
        (Side.right, r.centerRight),
        (Side.above, r.topCenter),
        (Side.below, r.bottomCenter),
      ]) {
        final d = (p - at).distance;
        if (d < least) {
          least = d;
          best = (key, side);
        }
      }
    }
    return best;
  }

  @override
  State<DeskMap> createState() => _DeskMapState();
}

class _DeskMapState extends State<DeskMap> {
  String? _held;
  int? _finger;
  Offset _by = Offset.zero;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return Container(
      height: widget.height,
      clipBehavior: Clip.antiAlias,
      decoration: BoxDecoration(
        color: p.raised,
        borderRadius: BorderRadius.circular(YfRadii.badge),
      ),
      child: LayoutBuilder(
        builder: (context, box) {
          final at = DeskMap.layout(widget.screens);
          if (at.isEmpty) return const SizedBox.shrink();
          final all = at.values.reduce((a, b) => a.expandToInclude(b));
          const gap = 3.0;
          // Room around, so that every side can be reached.
          final scale = math.min(
            (box.maxWidth - 48) / all.width,
            (box.maxHeight - 48) / all.height,
          );
          final origin = box.biggest.center(Offset.zero) - all.center * scale;
          Rect place(Rect r) => Rect.fromLTWH(
            r.left * scale + origin.dx,
            r.top * scale + origin.dy,
            r.width * scale,
            r.height * scale,
          ).deflate(gap);
          final fixed = {
            for (final s in widget.screens)
              if (s.at != null) s.id: at[s.id]!,
          };
          return Stack(
            children: [
              for (final s in widget.screens)
                AnimatedPositioned.fromRect(
                  key: ValueKey(s.id),
                  duration: _held == s.id || context.yfCalm ? Duration.zero : YfMotion.standard,
                  curve: YfMotion.curve,
                  rect: place(at[s.id]!).shift(_held == s.id ? _by : Offset.zero),
                  child: s.at != null
                      ? _Box(screen: s)
                      : Semantics(
                          label: '${s.name}, ${s.side.label.toLowerCase()} of the computer',
                          customSemanticsActions: {
                            for (final side in Side.values)
                              CustomSemanticsAction(
                                label: 'Move ${side.label.toLowerCase()}',
                              ): () => widget.onMoved(
                                s.id,
                                fixed.containsKey(s.beside) ? s.beside : fixed.keys.first,
                                side,
                              ),
                          },
                          // The page around it must not scroll while the screen is moved.
                          child: RawGestureDetector(
                            gestures: {
                              EagerGestureRecognizer:
                                  GestureRecognizerFactoryWithHandlers<EagerGestureRecognizer>(
                                    EagerGestureRecognizer.new,
                                    (_) {},
                                  ),
                            },
                            child: Listener(
                              behavior: HitTestBehavior.opaque,
                              onPointerDown: (e) {
                                if (_held != null) return;
                                setState(() {
                                  _held = s.id;
                                  _finger = e.pointer;
                                  _by = Offset.zero;
                                });
                              },
                              onPointerMove: (e) {
                                if (e.pointer == _finger) setState(() => _by += e.localDelta);
                              },
                              onPointerCancel: (e) {
                                if (e.pointer == _finger) setState(() => _held = _finger = null);
                              },
                              onPointerUp: (e) {
                                if (e.pointer != _finger) return;
                                final moved = _by.distance > kTouchSlop / 2;
                                final to = (place(at[s.id]!).center + _by - origin) / scale;
                                setState(() => _held = _finger = null);
                                if (!moved) return;
                                if (DeskMap.snap(fixed, to) case (final id, final side)) {
                                  widget.onMoved(s.id, id, side);
                                }
                              },
                              child: _Box(screen: s, held: _held == s.id),
                            ),
                          ),
                        ),
                ),
            ],
          );
        },
      ),
    );
  }
}

class _Box extends StatelessWidget {
  const _Box({required this.screen, this.held = false});

  final DeskScreen screen;
  final bool held;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final mine = screen.at == null;
    final dark = p.isDark ? p.bg : p.ink;
    final color = mine ? p.accent : dark;
    final ink = mine ? p.onAccent : (p.isDark ? p.ink : p.surface);
    final picture = screen.picture;
    return AnimatedScale(
      scale: held ? 1.04 : 1,
      duration: YfMotion.quick,
      child: Container(
        padding: picture == null ? const EdgeInsets.all(YfSpace.xs) : const EdgeInsets.all(5),
        decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(YfRadii.pill)),
        child: picture == null
            ? FittedBox(
                fit: BoxFit.scaleDown,
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(screen.name, style: YfType.strong.copyWith(color: ink)),
                    if (screen.detail.isNotEmpty)
                      Text(screen.detail, style: YfType.caption.copyWith(color: ink)),
                  ],
                ),
              )
            : Stack(
                fit: StackFit.expand,
                children: [
                  ClipRRect(borderRadius: BorderRadius.circular(YfSpace.xs), child: picture),
                  Align(
                    alignment: Alignment.bottomLeft,
                    child: Padding(
                      padding: const EdgeInsets.all(YfSpace.s),
                      child: FittedBox(
                        fit: BoxFit.scaleDown,
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: YfSpace.s,
                            vertical: YfSpace.xs,
                          ),
                          decoration: BoxDecoration(
                            color: dark,
                            borderRadius: BorderRadius.circular(YfRadii.pill),
                          ),
                          child: Text(
                            screen.name,
                            style: YfType.small.copyWith(color: p.isDark ? p.ink : p.surface),
                          ),
                        ),
                      ),
                    ),
                  ),
                ],
              ),
      ),
    );
  }
}

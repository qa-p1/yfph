import 'dart:async';
import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/screen_touch.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/media/screen_player.dart';
import 'package:yfph/ui/kept.dart';
import 'package:yfph/ui/sample_desktop.dart';

/// How far a [ScreenView] is zoomed in. Pages with a zoom button hold one.
class ScreenZoom extends ChangeNotifier {
  double scale = 1;
  Offset offset = Offset.zero;
  Size box = Size.zero;

  static const most = 6.0;

  /// Grows around [mid] and slides by [moved]. The picture never leaves the box.
  void by(double factor, Offset mid, [Offset moved = Offset.zero]) {
    final next = (scale * factor).clamp(1.0, most);
    // The point under the fingers stays there.
    offset = mid - (mid - offset) * (next / scale) + moved;
    scale = next;
    offset = Offset(
      offset.dx.clamp(box.width * (1 - scale), 0),
      offset.dy.clamp(box.height * (1 - scale), 0),
    );
    notifyListeners();
  }

  void step() => scale >= 3.9 ? reset() : by(2, box.center(Offset.zero));

  void reset() {
    scale = 1;
    offset = Offset.zero;
    notifyListeners();
  }
}

/// A screen of the computer. Touches and pens land on it exactly where they are.
class ScreenView extends ConsumerStatefulWidget {
  const ScreenView({
    super.key,
    required this.role,
    this.touch = true,
    this.pen = const PenFeel(),
    this.zoom,
    this.sample,
    this.fit = BoxFit.contain,
    this.waiting = 'Waiting for the picture',
    this.background,
    this.onAnyTouch,
  });

  final RoleId role;

  /// Off only shows.
  final bool touch;
  final PenFeel pen;

  /// Pinching zooms the picture itself. Without it, pinches go to the app on the computer.
  final ScreenZoom? zoom;

  /// What made-up devices show.
  final Widget? sample;
  final BoxFit fit;
  final String waiting;
  final Color? background;
  final VoidCallback? onAnyTouch;

  @override
  ConsumerState<ScreenView> createState() => _ScreenViewState();
}

class _ScreenViewState extends ConsumerState<ScreenView> {
  late final ScreenPlayer? _player;
  late final CoreApi _core;
  late final _hand = PictureHand(
    on: screenStreams[widget.role]!,
    send: _core.input,
    zoom: widget.zoom,
  );

  @override
  void initState() {
    super.initState();
    _core = ref.read(coreProvider);
    _player = ref.read(phoneMediaProvider)?.screens[widget.role];
  }

  @override
  void dispose() {
    _hand.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final player = _player;
    if (player == null) {
      final fake = ref.watch(coreProvider) is FakeCore;
      return _frame(
        context,
        const Size(1920, 1080),
        fake ? widget.sample ?? const SampleDesktop() : null,
      );
    }
    return ListenableBuilder(
      listenable: Listenable.merge([player.picture, player.size]),
      builder: (context, _) {
        final view = player.picture.value;
        return _frame(
          context,
          player.size.value,
          view == null
              ? null
              : RTCVideoView(
                  view,
                  objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
                  filterQuality: FilterQuality.medium,
                ),
        );
      },
    );
  }

  Widget _frame(BuildContext context, Size picture, Widget? child) {
    final p = context.yf;
    final problem = ref.myRole(widget.role).problem;
    if (child == null || picture.isEmpty) {
      return ColoredBox(
        color: widget.background ?? p.surface,
        child: Center(
          child: Padding(
            padding: const EdgeInsets.all(YfSpace.xl),
            child: Text(
              problem?.message ?? widget.waiting,
              textAlign: TextAlign.center,
              style: YfType.body.copyWith(color: problem == null ? p.inkSoft : p.warn),
            ),
          ),
        ),
      );
    }
    return LayoutBuilder(
      builder: (context, box) {
        final shown = applyBoxFit(widget.fit, picture, box.biggest).destination;
        final size = widget.fit == BoxFit.cover
            ? picture *
                  (box.maxWidth / picture.width > box.maxHeight / picture.height
                      ? box.maxWidth / picture.width
                      : box.maxHeight / picture.height)
            : shown;
        final rect = Alignment.center.inscribe(size, Offset.zero & box.biggest);
        final zoom = widget.zoom?..box = box.biggest;
        _hand
          ..rect = rect
          ..feel = widget.pen;
        Widget body = ColoredBox(
          color: widget.background ?? p.bg,
          child: ClipRect(
            child: Stack(
              fit: StackFit.expand,
              children: [Positioned.fromRect(rect: rect, child: child)],
            ),
          ),
        );
        if (zoom != null) {
          final inside = body;
          body = ClipRect(
            child: ListenableBuilder(
              listenable: zoom,
              builder: (_, _) => Transform(
                transform: Matrix4.translationValues(zoom.offset.dx, zoom.offset.dy, 0)
                  ..scaleByDouble(zoom.scale, zoom.scale, 1, 1),
                child: inside,
              ),
            ),
          );
        }
        if (!widget.touch) return body;
        return Semantics(
          label: 'Screen of the computer. Touch it to click there.',
          child: _hand.listen(onAny: widget.onAnyTouch, child: body),
        );
      },
    );
  }
}

/// Takes fingers and pens on a picture and sends them as points of it.
class PictureHand {
  PictureHand({required this.on, required this.send, this.zoom}) {
    _touch = ScreenTouch(send, on: on, onTwo: zoom == null ? null : _two, onHold: _tick);
  }

  final String on;
  final void Function(InputEvent) send;
  final ScreenZoom? zoom;
  late final ScreenTouch _touch;

  /// Where the picture is in the box that listens.
  Rect rect = Rect.zero;
  PenFeel feel = const PenFeel();

  /// Fingers do nothing. For drawing with only the pen.
  bool penOnly = false;

  /// A finger draws like a pen.
  bool fingerDraws = false;

  /// Called for everything a pen or drawing finger does.
  void Function(Offset at, double pressure, bool down)? onInk;

  Duration _penAt = const Duration(days: -1);
  int? _pen;
  bool _penNear = false;

  static void _tick() => unawaited(HapticFeedback.mediumImpact());

  bool _two(Offset mid, Offset moved, double scale) {
    final z = zoom!;
    // Not zoomed in, two fingers scroll what is under them.
    if (z.scale == 1 && scale == 1) return false;
    z.by(scale, mid, moved);
    return true;
  }

  Offset _at(Offset local) {
    final z = zoom;
    final p = z == null ? local : (local - z.offset) / z.scale;
    return Offset((p.dx - rect.left) / rect.width, (p.dy - rect.top) / rect.height);
  }

  static bool _isPen(PointerEvent e) =>
      e.kind == PointerDeviceKind.stylus || e.kind == PointerDeviceKind.invertedStylus;

  bool _inks(PointerEvent e) => _isPen(e) || (fingerDraws && (_pen == null || _pen == e.pointer));

  void _ink(PointerEvent e, {required bool down, bool near = true}) {
    final at = _at(e.localPosition);
    final span = e.pressureMax - e.pressureMin;
    final force = !_isPen(e)
        ? 0.5
        : span > 0
        ? (e.pressure - e.pressureMin) / span
        : e.pressure;
    final (tx, ty) = feel.tilt && _isPen(e) ? penTilt(e.tilt, e.orientation) : (0.0, 0.0);
    final strength = down ? feel.strength(force) : 0.0;
    send(
      PenInput(
        at.dx.clamp(0.0, 1.0),
        at.dy.clamp(0.0, 1.0),
        on: on,
        pressure: strength,
        tiltX: tx,
        tiltY: ty,
        eraser: feel.eraser || e.kind == PointerDeviceKind.invertedStylus,
        down: down,
        near: near,
      ),
    );
    _penNear = near;
    _penAt = e.timeStamp;
    onInk?.call(at, strength, down);
  }

  /// A hand that rests on the glass while the pen writes.
  bool _isPalm(PointerEvent e) =>
      _pen != null || e.timeStamp - _penAt < const Duration(milliseconds: 600);

  Widget listen({required Widget child, VoidCallback? onAny}) => Listener(
    behavior: HitTestBehavior.opaque,
    onPointerDown: (e) {
      onAny?.call();
      if (_inks(e)) {
        _touch.cancel();
        _pen = e.pointer;
        _ink(e, down: true);
      } else if (!penOnly && !_isPalm(e)) {
        _touch.down(e.pointer, _at(e.localPosition), e.localPosition, e.timeStamp);
      }
    },
    onPointerMove: (e) {
      if (e.pointer == _pen) {
        _ink(e, down: true);
      } else {
        _touch.move(e.pointer, _at(e.localPosition), e.localPosition, e.timeStamp);
      }
    },
    onPointerUp: (e) {
      if (e.pointer == _pen) {
        _pen = null;
        // A finger that drew is gone at once. A pen is still above the glass.
        _ink(e, down: false, near: _isPen(e));
      } else {
        _touch.up(e.pointer, e.timeStamp);
      }
    },
    onPointerCancel: (e) {
      if (e.pointer == _pen) {
        _pen = null;
        _ink(e, down: false, near: false);
      }
      _touch.cancel();
    },
    onPointerHover: (PointerHoverEvent e) {
      if (_isPen(e)) _ink(e, down: false);
    },
    child: MouseRegion(
      onExit: (e) {
        if (_penNear && _pen == null && _isPen(e)) _ink(e, down: false, near: false);
      },
      child: child,
    ),
  );

  void dispose() {
    _touch.cancel();
    if (_penNear) {
      send(PenInput(0.5, 0.5, on: on, near: false));
    }
  }
}

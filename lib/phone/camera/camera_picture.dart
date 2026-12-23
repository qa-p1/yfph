import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/media/camera_sender.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/ui/sample_picture.dart';

/// What the phone's camera sees right now. With made-up devices it is a drawing.
class CameraPicture extends ConsumerWidget {
  const CameraPicture({super.key, required this.front, this.off, this.contain = false, this.of});

  /// The front camera is shown like a mirror, as people expect from a camera on themselves.
  final bool front;

  /// Shown while the camera is off.
  final Widget? off;
  final bool contain;

  /// Another use of the camera than the webcam.
  final CameraSender? of;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final media = ref.watch(phoneMediaProvider);
    if (media == null) return off ?? const SamplePicture();
    return ValueListenableBuilder(
      valueListenable: (of ?? media.camera).picture,
      builder: (context, stream, _) => stream == null
          ? off ?? ColoredBox(color: context.yf.surface)
          : _Live(stream: stream, mirror: front, contain: contain),
    );
  }
}

class _Live extends StatefulWidget {
  const _Live({required this.stream, required this.mirror, required this.contain});

  final MediaStream stream;
  final bool mirror;
  final bool contain;

  @override
  State<_Live> createState() => _LiveState();
}

class _LiveState extends State<_Live> {
  final _view = RTCVideoRenderer();
  bool _ready = false;

  @override
  void initState() {
    super.initState();
    _view.initialize().then((_) {
      if (!mounted) return;
      _view.srcObject = widget.stream;
      setState(() => _ready = true);
    });
  }

  @override
  void didUpdateWidget(_Live old) {
    super.didUpdateWidget(old);
    if (_ready && !identical(old.stream, widget.stream)) _view.srcObject = widget.stream;
  }

  @override
  void dispose() {
    if (_ready) _view.srcObject = null;
    _view.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => !_ready
      ? ColoredBox(color: context.yf.surface)
      : RTCVideoView(
          _view,
          mirror: widget.mirror,
          objectFit: widget.contain
              ? RTCVideoViewObjectFit.RTCVideoViewObjectFitContain
              : RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
        );
}

/// Where a tap on a picture that fills [box] lands in the picture itself, from 0 to 1.
Offset pointInPicture(Offset tap, Size box, Size picture, {required bool mirrored}) {
  if (picture.isEmpty) return const Offset(.5, .5);
  final scale = (box.width / picture.width) > (box.height / picture.height)
      ? box.width / picture.width
      : box.height / picture.height;
  final shown = picture * scale;
  final x = (tap.dx + (shown.width - box.width) / 2) / shown.width;
  final y = (tap.dy + (shown.height - box.height) / 2) / shown.height;
  return Offset((mirrored ? 1 - x : x).clamp(0, 1), y.clamp(0, 1));
}

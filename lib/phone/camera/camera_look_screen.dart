import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/phone/camera/camera_picture.dart';
import 'package:yfph/ui/parts.dart';

/// Background, filter and more for the camera (`CameraLook.png`, always dark). The computer does
/// the work, so the phone stays cool, and the picture here is the one that others see.
class CameraLookScreen extends ConsumerWidget {
  const CameraLookScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final set = ref.roleSettings(RoleId.camera);
    final background = set.str('background', 'none');
    final own = ref.kept<String>('look.photo', '');
    void change(Map<String, Object?> patch) => ref.setRole(RoleId.camera, patch);

    Widget part(IconData icon, String label, String key, {bool both = false}) => LiveSlider(
      icon: icon,
      label: label,
      labelWidth: 104,
      min: both ? -100 : 0,
      value: set.num0(key) * 100,
      onMoving: (v) => change({key: v / 100}),
      onChanged: (v) => change({key: v / 100}),
    );

    return DarkPage(
      builder: (context) {
        return YfPage(
          title: 'Look',
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(YfRadii.picture),
              child: AspectRatio(
                aspectRatio: 1.08,
                child: LookPicture(id: ref.live.me.id, fallback: _front(set)),
              ),
            ),
            if (ref.myRole(RoleId.camera).run == RoleRun.off)
              YfPrimaryButton(
                label: 'Turn the camera on',
                icon: Ph.videoCamera,
                onTap: () => unawaited(ref.startRole(context, RoleId.camera)),
              ),
            const YfSection('Background'),
            YfChips<String>(
              choices: [
                const YfChoice('none', 'My room'),
                const YfChoice('blur', 'Blur'),
                const YfChoice('studio_warm', 'Studio'),
                const YfChoice('cobalt_loft', 'Loft'),
                const YfChoice('office_soft', 'Office'),
                const YfChoice('sunset_wash', 'Sunset'),
                const YfChoice('midnight_glow', 'Midnight'),
                const YfChoice('green', 'Green screen'),
                YfChoice(own.isEmpty ? '+photo' : own, 'Your photo'),
              ],
              value: background,
              onChanged: (v) =>
                  v == '+photo' ? unawaited(_photo(context, ref)) : change({'background': v}),
            ),
            if (own.isNotEmpty && background == own)
              YfQuietButton(
                label: 'Choose another photo',
                icon: Ph.image,
                onPage: true,
                onTap: () => unawaited(_photo(context, ref)),
              ),
            if (background == 'blur') YfCard(child: part(Ph.drop, 'Blur', 'blur')),
            const YfSection('Filter'),
            YfChips<String>(
              scroll: true,
              choices: const [
                YfChoice('none', 'None'),
                YfChoice('warm', 'Warm'),
                YfChoice('cool', 'Cool'),
                YfChoice('mono', 'Mono'),
                YfChoice('cinema', 'Film'),
                YfChoice('crisp', 'Crisp'),
                YfChoice('soft', 'Soft'),
                YfChoice('vintage', 'Vintage'),
              ],
              value: set.str('filter', 'none'),
              onChanged: (v) => change({'filter': v}),
            ),
            YfCard.rows([
              part(Ph.sparkle, 'Skin smooth', 'skin_smooth'),
              part(Ph.lightbulb, 'Face light', 'face_light'),
              part(Ph.sun, 'Brightness', 'brightness', both: true),
              part(Ph.thermometer, 'Warmth', 'warmth', both: true),
            ]),
            YfCard.rows([
              YfSwitchRow(
                icon: Ph.userFocus,
                title: 'Follow my face',
                detail: 'Keeps you centred when you move',
                value: set.yes('follow'),
                onChanged: (v) => change({'follow': v}),
              ),
              YfSwitchRow(
                icon: Ph.eye,
                title: 'Look at the lens',
                detail: 'Corrects your eye line a little',
                value: set.yes('eye_contact'),
                onChanged: (v) => change({'eye_contact': v}),
              ),
              YfSwitchRow(
                icon: Ph.handPeace,
                title: 'Gesture zoom',
                detail: 'Show two fingers to zoom, a fist to go back',
                value: set.yes('gesture_zoom'),
                onChanged: (v) => change({'gesture_zoom': v}),
              ),
            ]),
          ],
        );
      },
    );
  }

  static bool _front(Map<String, Object?> set) => set.str('lens', 'front') == 'front';

  Future<void> _photo(BuildContext context, WidgetRef ref) async {
    final f = await pickFile(photo: true);
    if (f == null || !context.mounted) return;
    final core = ref.read(coreProvider);
    await tryIt(context, () async {
      final got = await core.ask('look.photo', {
        'upload': await sendFile(core, f.bytes),
        'name': f.name,
      });
      final name = got.str('background');
      ref
        ..keep('look.photo', name)
        ..setRole(RoleId.camera, {'background': name});
    });
  }
}

final _watchedProvider = NotifierProvider.autoDispose<_Watched, int>(_Watched.new);

/// Asks the computer for the pictures that are on the screen, and for no others.
class _Watched extends Notifier<int> {
  final _ids = <String, int>{};
  late CoreApi _core;

  @override
  int build() {
    _core = ref.watch(coreProvider);
    ref
      ..watch(reachableProvider)
      ..onDispose(() => _core.hint('look', {'on': false}));
    if (_ids.isNotEmpty) scheduleMicrotask(_tell);
    return 0;
  }

  void _tell() => _core.hint('look', {'on': _ids.isNotEmpty, 'ids': _ids.keys.toList()});

  void show(String id) {
    if (!ref.mounted) return;
    if ((_ids[id] = (_ids[id] ?? 0) + 1) == 1) _tell();
  }

  void hide(String id) {
    final n = (_ids[id] ?? 1) - 1;
    if (n > 0) {
      _ids[id] = n;
      return;
    }
    _ids.remove(id);
    if (ref.mounted) _tell();
  }
}

/// The finished picture of one camera, as the computer makes it. Until it comes, and for this
/// phone's own camera, the plain picture is shown.
class LookPicture extends ConsumerStatefulWidget {
  const LookPicture({
    super.key,
    required this.id,
    this.fallback,
    this.sample = const SamplePicture(),
    this.onSize,
  });

  final String id;

  /// Whether the front camera is on, for this phone's own picture. Null shows nothing meanwhile.
  final bool? fallback;

  /// What made-up devices see.
  final Widget sample;

  /// The shape of the picture, on its first arrival and on every change.
  final ValueChanged<Size>? onSize;

  @override
  ConsumerState<LookPicture> createState() => _LookPictureState();
}

class _LookPictureState extends ConsumerState<LookPicture> {
  late final _Watched _watched;
  Uint8List? _jpg;
  Size? _size;
  StreamSubscription<ToldEvent>? _sub;
  Timer? _old;

  @override
  void initState() {
    super.initState();
    _watched = ref.read(_watchedProvider.notifier);
    scheduleMicrotask(() => _watched.show(widget.id));
    _sub = ref.read(coreProvider).told('look').where((e) => e.v['id'] == widget.id).listen((e) {
      if (!mounted) return;
      _old?.cancel();
      _old = Timer(const Duration(seconds: 2), () {
        if (mounted) setState(() => _jpg = null);
      });
      setState(() => _jpg = base64Decode(e.v.str('jpg')));
      final size = Size(e.v.num0('w').toDouble(), e.v.num0('h').toDouble());
      if (size != _size && !size.isEmpty) widget.onSize?.call(_size = size);
    });
  }

  @override
  void dispose() {
    _watched.hide(widget.id);
    _old?.cancel();
    unawaited(_sub?.cancel());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    ref.watch(_watchedProvider);
    final jpg = _jpg;
    if (jpg != null) {
      return Image.memory(
        jpg,
        fit: BoxFit.cover,
        gaplessPlayback: true,
        semanticLabel: 'What others see',
      );
    }
    final front = widget.fallback;
    if (ref.watch(phoneMediaProvider) == null && ref.watch(coreProvider) is FakeCore) {
      return widget.sample;
    }
    return front == null
        ? ColoredBox(
            color: context.yf.raised,
            child: Icon(Ph.videoCameraSlash, color: context.yf.inkFaint, size: 32),
          )
        : CameraPicture(front: front);
  }
}

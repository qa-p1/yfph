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
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/sample_desk.dart';
import 'package:yfph/ui/sample_dog.dart';

/// The name that the computer's own screen has among the cameras.
const screenSource = 'screen';

/// One thing that can be shown.
class CamSource {
  const CamSource({
    required this.id,
    required this.name,
    required this.detail,
    required this.icon,
    required this.on,
  });

  final String id;
  final String name;
  final String detail;
  final IconData icon;
  final bool on;

  static List<CamSource> of(CoreState s, String pcName, {required bool screenOn}) {
    bool live(String id) => const {
      RoleRun.on,
      RoleRun.starting,
      RoleRun.paused,
    }.contains(s.roles[id]?[RoleId.camera]?.run);
    final others = s.devices.where((d) => d.kind.isPhone && d.id != s.me.id);
    return [
      if (s.me.kind.isPhone)
        CamSource(
          id: s.me.id,
          name: 'This phone',
          detail: s.me.battery == null ? s.me.name : '${s.me.battery}%',
          icon: Ph.deviceMobile,
          on: live(s.me.id),
        ),
      for (final d in others)
        if (d.link == LinkStatus.connected || live(d.id))
          CamSource(
            id: d.id,
            name: d.name,
            detail: d.battery == null ? 'Connected' : '${d.battery}%',
            icon: Ph.deviceMobileCamera,
            on: live(d.id),
          ),
      CamSource(
        id: screenSource,
        name: 'PC screen',
        detail: pcName,
        icon: Ph.monitor,
        on: screenOn,
      ),
    ];
  }
}

/// The picture of one source. Made-up ones show different things.
class SourcePicture extends StatelessWidget {
  SourcePicture(this.id) : super(key: ValueKey('picture $id'));

  final String id;

  @override
  Widget build(BuildContext context) => LookPicture(
    id: id,
    sample: switch (id) {
      screenSource => const SampleDesktop(),
      'phone-old' => const SampleDesk(),
      'tablet-ipad' => const SampleDog(),
      _ => const SamplePicture(),
    },
  );
}

/// What the cameras of all phones share.
Map<String, Object?> directorSettings(CoreState s) {
  for (final r in s.roles.values) {
    final cam = r[RoleId.camera];
    if (cam != null && cam.run != RoleRun.off) return cam.settings;
  }
  return const {};
}

const cameraFilters = [
  YfChoice('none', 'None'),
  YfChoice('warm', 'Warm'),
  YfChoice('cool', 'Cool'),
  YfChoice('mono', 'Mono'),
  YfChoice('cinema', 'Film'),
  YfChoice('crisp', 'Crisp'),
  YfChoice('soft', 'Soft'),
  YfChoice('vintage', 'Vintage'),
];

/// What is behind the person. Also a photo of their own.
class BackgroundChips extends ConsumerWidget {
  const BackgroundChips({
    super.key,
    required this.value,
    required this.onChanged,
    this.inCard = false,
  });

  final String value;
  final ValueChanged<String> onChanged;
  final bool inCard;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final own = ref.kept<String>('look.photo', '');
    return YfChips<String>(
      inCard: inCard,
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
      value: value,
      onChanged: (v) =>
          v == '+photo' ? unawaited(pickBackground(context, ref, onChanged)) : onChanged(v),
    );
  }
}

/// Asks for a photo and gives it to the computer as a background.
Future<void> pickBackground(BuildContext context, WidgetRef ref, ValueChanged<String> done) async {
  final f = await pickFile(photo: true);
  if (f == null || !context.mounted) return;
  final core = ref.read(coreProvider);
  await tryIt(context, () async {
    final got = await core.ask('look.photo', {
      'upload': await sendFile(core, f.bytes),
      'name': f.name,
    });
    final name = got.str('background');
    ref.keep('look.photo', name);
    done(name);
  });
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
    this.meanwhile,
    this.sample = const SamplePicture(),
    this.onSize,
  });

  final String id;

  /// What is shown until the picture comes.
  final Widget? meanwhile;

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
    if (ref.watch(coreProvider) is FakeCore) return widget.sample;
    return widget.meanwhile ??
        ColoredBox(
          color: context.yf.raised,
          child: Icon(Ph.videoCameraSlash, color: context.yf.inkFaint, size: 32),
        );
  }
}

/// The small picture. It can be dragged into any corner.
class CornerPicture extends StatefulWidget {
  const CornerPicture({
    super.key,
    required this.corner,
    required this.onMoved,
    required this.child,
  });

  final String corner;
  final ValueChanged<String> onMoved;
  final Widget child;

  @override
  State<CornerPicture> createState() => _CornerPictureState();
}

class _CornerPictureState extends State<CornerPicture> {
  Offset? _drag;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final size = Size(box.maxWidth * 0.28, box.maxHeight * 0.4);
      const gap = YfSpace.m;
      final home = Offset(
        widget.corner.endsWith('l') ? gap : box.maxWidth - size.width - gap,
        widget.corner.startsWith('t') ? gap : box.maxHeight - size.height - gap,
      );
      final at = _drag ?? home;
      return Stack(
        children: [
          AnimatedPositioned(
            duration: _drag == null ? const Duration(milliseconds: 180) : Duration.zero,
            curve: Curves.easeOut,
            left: at.dx,
            top: at.dy,
            width: size.width,
            height: size.height,
            child: GestureDetector(
              onPanStart: (_) => setState(() => _drag = home),
              onPanUpdate: (d) => setState(() => _drag = (_drag ?? home) + d.delta),
              onPanEnd: (_) {
                final mid = (_drag ?? home) + size.center(Offset.zero);
                final c =
                    '${mid.dy < box.maxHeight / 2 ? 't' : 'b'}'
                    '${mid.dx < box.maxWidth / 2 ? 'l' : 'r'}';
                setState(() => _drag = null);
                if (c != widget.corner) widget.onMoved(c);
              },
              child: DecoratedBox(
                position: DecorationPosition.foreground,
                decoration: BoxDecoration(
                  borderRadius: BorderRadius.circular(YfRadii.chip),
                  border: Border.all(color: context.yf.bg, width: 2),
                ),
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(YfRadii.chip),
                  child: widget.child,
                ),
              ),
            ),
          ),
        ],
      );
    },
  );
}

class SourceTile extends StatelessWidget {
  const SourceTile({super.key, required this.source, required this.selected, required this.onTap});

  final CamSource source;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final ink = selected ? p.onAccent : p.ink;
    return YfPress(
      onTap: onTap,
      selected: selected,
      label: source.on ? 'Show ${source.name}' : 'Start ${source.name}',
      color: selected ? p.accent : p.surface,
      radius: YfRadii.card,
      haptic: true,
      child: MediaQuery.withClampedTextScaling(
        maxScaleFactor: 1.15,
        child: Padding(
          padding: const EdgeInsets.all(YfSpace.xs),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Expanded(
                child: ClipRRect(
                  borderRadius: BorderRadius.circular(YfRadii.chip),
                  child: SizedBox(
                    width: double.infinity,
                    child: source.on
                        ? SourcePicture(source.id)
                        : ColoredBox(
                            color: p.raised,
                            child: Icon(source.icon, size: 30, color: p.inkSoft),
                          ),
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(YfSpace.s, YfSpace.s, YfSpace.s, YfSpace.xs),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      source.name,
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: YfType.strong.copyWith(color: ink),
                    ),
                    Text(
                      source.on ? source.detail : 'Tap to start',
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                      style: YfType.small.copyWith(color: selected ? p.onAccent : p.inkSoft),
                    ),
                  ],
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

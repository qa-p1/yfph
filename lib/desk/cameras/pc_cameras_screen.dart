import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/desk/on_phone.dart';
import 'package:yfph/ui/camera_parts.dart';
import 'package:yfph/ui/parts.dart';

/// The cameras of all phones, how they look, and which one others see (`PCCameras.png`).
class PcCamerasScreen extends ConsumerStatefulWidget {
  const PcCamerasScreen({super.key});

  @override
  ConsumerState<PcCamerasScreen> createState() => _PcCamerasScreenState();
}

class _PcCamerasScreenState extends ConsumerState<PcCamerasScreen> {
  CoreApi get _core => ref.read(coreProvider);

  /// The phone that shows the teleprompter.
  String? _reading;

  void _direct(Map<String, Object?> patch) => _core.hint('director', patch);

  Future<void> _tap(CamSource s) => tryIt(context, () async {
    if (!s.on) {
      if (s.id == screenSource) {
        await _core.ask('director', {'with_screen': true});
      } else {
        await _core.run(StartRole(s.id, RoleId.camera, const {}));
      }
    }
    await _core.ask('director', {'active': s.id});
  });

  Future<void> _off(CamSource s) => tryIt(context, () async {
    s.id == screenSource
        ? await _core.ask('director', {'with_screen': false})
        : await _core.run(StopRole(s.id, _core.now.webcam(s.id)?.$1 ?? RoleId.camera));
  });

  Future<void> _prompter(Device phone, bool on) async {
    if (!on) {
      _core.hint('prompter', const {'do': 'close'}, phone.id);
      return setState(() => _reading = null);
    }
    _core.hint('prompter', {'text': ref.keptNow('prompter.text', '')}, phone.id);
    if (await openOnPhone(context, _core, phone, 'prompter') && mounted) {
      setState(() => _reading = phone.id);
    }
  }

  Future<void> _write(String phone) async {
    final text = await askText(
      context,
      title: 'Your script',
      yes: 'Save',
      start: ref.keptNow('prompter.text', ''),
      hint: 'Type or paste what you want to say',
      max: 40000,
      lines: 10,
      keyboard: TextInputType.multiline,
    );
    if (text == null || !mounted) return;
    ref.keep('prompter.text', text.trim());
    _core.hint('prompter', {'text': text.trim()}, phone);
  }

  @override
  Widget build(BuildContext context) {
    final s = ref.live;
    final director = directorSettings(s);
    final sources = CamSource.of(s, s.me.name, screenOn: director.yes('with_screen'));
    final on = [
      for (final c in sources)
        if (c.on) c,
    ];
    final active = on.where((c) => c.id == director.str('active')).firstOrNull ?? on.firstOrNull;
    final camera = s.webcam(active?.id)?.$2;
    // How a picture looks is only chosen for a person in front of the camera.
    final looks = s.webcam(active?.id)?.$1 == RoleId.camera;
    final setup = s.setup.where((x) => x.id == 'camera').firstOrNull;
    final usedBy = s.roles.keys.map((id) => s.webcam(id)?.$2.usedBy).nonNulls.firstOrNull;
    final ready = ref.watch(topicProvider('shoot'))?.maps('phones') ?? const [];

    final left = <Widget>[
      _Picture(
        active: active,
        others: on,
        pip: director['pip'],
        onCorner: (pip) => _direct({'pip': pip}),
        onStart: sources.where((c) => c.id != screenSource).firstOrNull == null
            ? null
            : () => unawaited(_tap(sources.first)),
      ),
      if (sources.length > 1)
        LayoutBuilder(
          builder: (context, box) {
            final columns = (box.maxWidth / 150).floor().clamp(2, 4);
            final w = (box.maxWidth - YfSpace.cards * (columns - 1)) / columns;
            return Wrap(
              spacing: YfSpace.cards,
              runSpacing: YfSpace.cards,
              children: [
                for (final c in sources)
                  SizedBox(
                    width: w,
                    height: 142,
                    child: SourceTile(
                      source: c,
                      selected: c.id == active?.id,
                      onTap: () => unawaited(_tap(c)),
                    ),
                  ),
              ],
            );
          },
        ),
      if (active != null)
        YfQuietButton(
          label: active.id == screenSource ? 'Hide the PC screen' : 'Turn off ${active.name}',
          icon: Ph.power,
          onPage: true,
          onTap: () => unawaited(_off(active)),
        ),
      for (final r in ready)
        YfCard(
          child: YfRow(
            icon: Ph.camera,
            title: '${r.str('name')} waits for the button',
            detail: 'Its photo comes to Pictures on this computer',
            trailing: InlineButton(
              label: 'Take a photo',
              primary: true,
              onTap: () =>
                  unawaited(tryIt(context, () => _core.ask('shoot.now', {'phone': r['id']}))),
            ),
          ),
        ),
    ];

    final spare = on.where((c) => c.id != active?.id).firstOrNull;
    final pipOn = director['pip'] is Map;
    final phone = s.devices.where((d) => d.id == active?.id).firstOrNull;
    final state = setup == null
        ? null
        : YfCard(
            child: YfRow(
              icon: Ph.videoCamera,
              title: setup.title,
              detail: setup.why,
              trailing: setup.state == SetupState.ok
                  ? const YfPill('Ready', accent: true)
                  : InlineButton(
                      label: 'Set up',
                      primary: true,
                      onTap: () =>
                          unawaited(tryIt(context, () => _core.run(const RunSetup('camera')))),
                    ),
            ),
          );

    final right = <Widget>[
      if (camera != null && phone != null && looks) ..._look(context, phone, camera.settings),
      YfCard.rows([
        if (camera != null && phone != null && looks)
          YfSwitchRow(
            icon: Ph.userFocus,
            title: 'Follow my face',
            value: camera.settings.yes('follow'),
            onChanged: (v) => _change(phone, {'follow': v}),
          ),
        YfSwitchRow(
          icon: Ph.pictureInPicture,
          title: 'Picture in picture',
          detail: on.length < 2 ? 'Start a second camera first' : null,
          value: pipOn && spare != null,
          onChanged: spare == null
              ? null
              : (v) => _direct({
                  'pip': v ? {'source': spare.id, 'corner': 'br', 'scale': 0.28} : null,
                }),
        ),
        YfSwitchRow(
          icon: Ph.waveform,
          title: 'Cut to whoever talks',
          detail: on.length < 2 ? 'Needs two cameras' : null,
          value: director.yes('auto_cut') && on.length > 1,
          onChanged: on.length < 2 ? null : (v) => _direct({'auto_cut': v}),
        ),
        if (on.length > 1)
          YfSwitchRow(
            icon: Ph.gitMerge,
            title: 'Fade between cameras',
            value: director.yes('fade', or: true),
            onChanged: (v) => _direct({'fade': v}),
          ),
        if (phone != null) ...[
          YfSwitchRow(
            icon: Ph.textAlignLeft,
            title: 'Teleprompter',
            detail: _reading == phone.id ? 'Shown on ${phone.name}' : null,
            value: _reading == phone.id,
            onChanged: (v) => unawaited(_prompter(phone, v)),
          ),
          if (_reading == phone.id)
            PairRow([
              YfQuietButton(
                label: 'Write',
                icon: Ph.pencilSimple,
                onTap: () => unawaited(_write(phone.id)),
              ),
              YfQuietButton(
                label: 'Start or pause',
                icon: Ph.playPause,
                onTap: () => _core.hint('prompter', const {'do': 'toggle'}, phone.id),
              ),
            ]),
        ],
      ]),
      if (setup != null && setup.state == SetupState.ok) state!,
    ];

    final narrow = MediaQuery.sizeOf(context).width < 640;
    final test = InlineButton(
      label: 'Test in your browser',
      icon: Ph.play,
      onPage: true,
      onTap: () => unawaited(tryIt(context, () => _core.run(const TestSetup('camera')))),
    );
    return YfPage(
      title: 'Cameras',
      back: false,
      maxWidth: 1120,
      actions: [
        if (setup?.state == SetupState.ok && !narrow) test,
        if (active != null) YfLive(usedBy == null ? 'Live' : 'On in $usedBy'),
      ],
      children: [
        if (setup?.state == SetupState.ok && narrow) test,
        if (setup != null && setup.state != SetupState.ok) state!,
        if (camera?.problem case final problem?) SetupCard(failure: problem, setup: 'camera'),
        TwoPanes(left: left, right: right),
      ],
    );
  }

  void _change(Device phone, Map<String, Object?> patch) =>
      unawaited(_core.run(ChangeRole(phone.id, RoleId.camera, patch)).catchError((Object _) {}));

  /// How the picture of one phone looks.
  List<Widget> _look(BuildContext context, Device phone, Map<String, Object?> set) {
    final p = context.yf;
    void change(Map<String, Object?> patch) => _change(phone, patch);
    Widget part(String label, double now, Map<String, Object?> Function(double) to) => LiveSlider(
      label: label,
      labelWidth: 104,
      value: now.clamp(0, 100).toDouble(),
      onMoving: (v) => change(to(v)),
      onChanged: (v) => change(to(v)),
    );
    Widget plain(String label, String key) =>
        part(label, set.num0(key) * 100, (v) => {key: v / 100});
    final front = set.str('lens', 'front') == 'front';
    return [
      YfCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: YfSpace.m,
          children: [
            Text('Background', style: YfType.strong.copyWith(color: p.ink)),
            BackgroundChips(
              inCard: true,
              value: set.str('background', 'none'),
              onChanged: (v) => change({'background': v}),
            ),
            if (set.str('background') == 'blur') plain('Blur', 'blur'),
          ],
        ),
      ),
      YfCard.rows([
        part('Zoom', (set.num0('zoom', 1) - 1) / 4 * 100, (v) => {'zoom': 1 + v / 25}),
        part('Brightness', (set.num0('brightness') + 1) * 50, (v) => {'brightness': v / 50 - 1}),
        part('Warmth', (set.num0('warmth') + 1) * 50, (v) => {'warmth': v / 50 - 1}),
        plain('Skin smooth', 'skin_smooth'),
        plain('Face light', 'face_light'),
      ]),
      YfCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: YfSpace.m,
          children: [
            Text('Filter', style: YfType.strong.copyWith(color: p.ink)),
            YfChips<String>(
              inCard: true,
              choices: cameraFilters,
              value: set.str('filter', 'none'),
              onChanged: (v) => change({'filter': v}),
            ),
            Text('Camera of ${phone.name}', style: YfType.strong.copyWith(color: p.ink)),
            YfChips<bool>(
              inCard: true,
              choices: const [YfChoice(true, 'Front'), YfChoice(false, 'Back')],
              value: front,
              onChanged: (v) => change({'lens': v ? 'front' : 'back', 'zoom': 1.0}),
            ),
            YfChips<int>(
              inCard: true,
              choices: const [YfChoice(720, '720p'), YfChoice(1080, '1080p'), YfChoice(2160, '4K')],
              value: set.num0('res', 1080).toInt(),
              onChanged: (v) => change({'res': v}),
            ),
          ],
        ),
      ),
      YfCard.rows([
        YfSwitchRow(
          icon: Ph.flipHorizontal,
          title: 'Mirror',
          value: set.yes('mirror'),
          onChanged: (v) => change({'mirror': v}),
        ),
        YfSwitchRow(
          icon: Ph.eye,
          title: 'Look at the lens',
          value: set.yes('eye_contact'),
          onChanged: (v) => change({'eye_contact': v}),
        ),
        YfSwitchRow(
          icon: Ph.handPeace,
          title: 'Gesture zoom',
          value: set.yes('gesture_zoom'),
          onChanged: (v) => change({'gesture_zoom': v}),
        ),
      ]),
    ];
  }
}

/// What others see right now.
class _Picture extends ConsumerWidget {
  const _Picture({
    required this.active,
    required this.others,
    required this.pip,
    required this.onCorner,
    required this.onStart,
  });

  final CamSource? active;
  final List<CamSource> others;
  final Object? pip;
  final ValueChanged<Map<String, Object?>> onCorner;
  final VoidCallback? onStart;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final small = switch (pip) {
      final Map<Object?, Object?> m => {for (final e in m.entries) '${e.key}': e.value},
      _ => null,
    };
    final corner = small == null
        ? null
        : others.where((c) => c.id == small.str('source') && c.id != active?.id).firstOrNull;
    return AspectRatio(
      aspectRatio: 1.486,
      child: ClipRRect(
        borderRadius: BorderRadius.circular(YfRadii.picture),
        child: active == null
            ? ColoredBox(
                color: p.surface,
                child: Center(
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    spacing: YfSpace.m,
                    children: [
                      Icon(Ph.videoCamera, size: 40, color: p.inkFaint),
                      Text(
                        onStart == null ? 'Connect a phone to use its camera' : 'No camera is on',
                        style: YfType.strong.copyWith(color: p.inkSoft),
                      ),
                      if (onStart != null)
                        InlineButton(label: 'Start the camera', primary: true, onTap: onStart),
                    ],
                  ),
                ),
              )
            : Stack(
                fit: StackFit.expand,
                children: [
                  SourcePicture(active!.id),
                  if (corner != null)
                    CornerPicture(
                      corner: small!.str('corner', 'br'),
                      onMoved: (c) => onCorner({...small, 'corner': c}),
                      child: SourcePicture(corner.id),
                    ),
                ],
              ),
      ),
    );
  }
}

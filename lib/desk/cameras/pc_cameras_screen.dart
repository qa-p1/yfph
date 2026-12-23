import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Computer Cameras director & look screen (`PCCameras.png`).
class PcCamerasScreen extends ConsumerStatefulWidget {
  const PcCamerasScreen({super.key});

  @override
  ConsumerState<PcCamerasScreen> createState() => _PcCamerasScreenState();
}

class _PcCamerasScreenState extends ConsumerState<PcCamerasScreen> {
  String _selectedSource = 'front';
  bool _pip = false;
  bool _autoCut = false;
  bool _prompter = false;

  static const _sources = [
    ('front', 'Front', Ph.userCircle),
    ('desk', 'Desk', Ph.fileText),
    ('room', 'Room', Ph.house),
    ('screen', 'PC screen', Ph.monitor),
  ];

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final p = context.yf;

    final primaryPhone = state.devices.where((d) => d.kind.isPhone).firstOrNull;
    final targetId = primaryPhone?.id ?? state.me.id;
    final camStatus = state.roles[targetId]?[RoleId.camera];
    final settings = camStatus?.settings ?? const <String, Object?>{};
    final background = settings['background'] as String? ?? 'none';
    final zoom = (((settings['zoom'] as num?)?.toDouble() ?? 1.0) - 0.5) / 4.5 * 100;
    final brightness = (((settings['brightness'] as num?)?.toDouble() ?? 0.08) + 1) * 50;
    final warmth = (((settings['warmth'] as num?)?.toDouble() ?? -0.08) + 1) * 50;
    final follow = settings['follow'] as bool? ?? true;
    final camSetup = state.setup
        .where((s) => s.id == 'camera' && s.state != SetupState.ok)
        .firstOrNull;

    void updateCam(Map<String, Object?> patch) {
      core.run(ChangeRole(targetId, RoleId.camera, patch));
    }

    final previewPane = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.cards,
      children: [
        // Main camera monitor card
        ClipRRect(
          borderRadius: BorderRadius.circular(YfRadii.picture),
          child: AspectRatio(
            aspectRatio: 16 / 10,
            child: Container(
              color: YfSwatch.night.color,
              child: StreamBuilder<PreviewFrame>(
                stream: core.preview(targetId),
                builder: (context, snap) => Stack(
                  fit: StackFit.expand,
                  children: [
                    Center(
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        spacing: YfSpace.s,
                        children: [
                          Icon(
                            _sources.where((s) => s.$1 == _selectedSource).first.$3,
                            size: 56,
                            color: YfSwatch.apricot.color,
                          ),
                          Text(
                            state.me.kind == DeviceKind.macos
                                ? 'OBS Virtual Camera'
                                : 'yfph Camera',
                            style: YfType.title.copyWith(color: YfSwatch.night.on),
                          ),
                        ],
                      ),
                    ),
                    if (_pip)
                      Positioned(
                        right: YfSpace.m,
                        bottom: YfSpace.m,
                        child: Container(
                          width: 96,
                          height: 60,
                          decoration: BoxDecoration(
                            color: p.accent,
                            borderRadius: BorderRadius.circular(YfRadii.chip),
                            border: Border.all(color: p.onAccent, width: 2),
                          ),
                          alignment: Alignment.center,
                          child: Text('PiP', style: YfType.caption.copyWith(color: p.onAccent)),
                        ),
                      ),
                  ],
                ),
              ),
            ),
          ),
        ),
        // Source selector thumbnails
        Row(
          spacing: YfSpace.s,
          children: [
            for (final src in _sources)
              Expanded(
                child: YfPress(
                  onTap: () {
                    setState(() => _selectedSource = src.$1);
                    updateCam({'source': src.$1});
                  },
                  radius: YfRadii.card,
                  color: _selectedSource == src.$1 ? p.accent : p.surface,
                  selected: _selectedSource == src.$1,
                  label: 'Switch camera to ${src.$2}',
                  child: Padding(
                    padding: const EdgeInsets.all(YfSpace.s),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: YfSpace.xs,
                      children: [
                        Container(
                          height: 52,
                          decoration: BoxDecoration(
                            color: _selectedSource == src.$1 ? YfSwatch.night.color : p.raised,
                            borderRadius: BorderRadius.circular(YfRadii.chip),
                          ),
                          alignment: Alignment.center,
                          child: Icon(
                            src.$3,
                            size: 22,
                            color: _selectedSource == src.$1 ? p.onAccent : p.accentText,
                          ),
                        ),
                        Text(
                          src.$2,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: YfType.caption.copyWith(
                            color: _selectedSource == src.$1 ? p.onAccent : p.ink,
                            fontWeight: FontWeight.w600,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
          ],
        ),
      ],
    );

    final controlsPane = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.cards,
      children: [
        YfCard(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: YfSpace.m,
            children: [
              Text('Background', style: YfType.strong.copyWith(color: p.ink)),
              YfChips<String>(
                choices: const [
                  YfChoice('none', 'My room'),
                  YfChoice('blur', 'Blur'),
                  YfChoice('beach', 'Beach'),
                ],
                value: background == 'blur' || background == 'beach' ? background : 'none',
                onChanged: (v) => updateCam({'background': v}),
              ),
            ],
          ),
        ),
        YfCard.rows([
          YfSliderRow(
            label: 'Zoom',
            value: zoom.clamp(0, 100),
            onChanged: (v) => updateCam({'zoom': 0.5 + (v / 100) * 4.5}),
          ),
          YfSliderRow(
            label: 'Brightness',
            value: brightness.clamp(0, 100),
            onChanged: (v) => updateCam({'brightness': (v / 50) - 1}),
          ),
          YfSliderRow(
            label: 'Warmth',
            value: warmth.clamp(0, 100),
            onChanged: (v) => updateCam({'warmth': (v / 50) - 1}),
          ),
        ]),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.cornersOut,
            title: 'Follow my face',
            value: follow,
            onChanged: (v) => updateCam({'follow': v}),
          ),
          YfSwitchRow(
            icon: Ph.pictureInPicture,
            title: 'Picture in picture',
            value: _pip,
            onChanged: (v) {
              setState(() => _pip = v);
              updateCam({'pip': v});
            },
          ),
          YfSwitchRow(
            icon: Ph.waveform,
            title: 'Cut to whoever talks',
            value: _autoCut,
            onChanged: (v) {
              setState(() => _autoCut = v);
              updateCam({'auto_cut': v});
            },
          ),
          YfSwitchRow(
            icon: Ph.textAlignLeft,
            title: 'Teleprompter',
            value: _prompter,
            onChanged: (v) {
              setState(() => _prompter = v);
              updateCam({'prompter': v});
            },
          ),
        ]),
      ],
    );

    return YfPage(
      title: 'Cameras',
      back: false,
      maxWidth: 1120,
      actions: [
        InlineButton(
          label: 'Test in a call',
          icon: Ph.play,
          onPage: true,
          onTap: () => core.run(const TestSetup('camera')),
        ),
        if (camStatus?.usedBy != null) YfLive('On in ${camStatus!.usedBy}'),
      ],
      children: [
        if (camSetup != null)
          YfCard(
            child: YfRow(
              icon: Ph.videoCamera,
              title: camSetup.title,
              detail: camSetup.why,
              trailing: InlineButton(
                label: 'Set up',
                primary: true,
                onTap: () => core.run(const RunSetup('camera')),
              ),
            ),
          ),
        LayoutBuilder(
          builder: (context, c) {
            if (c.maxWidth < 720) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.cards,
                children: [previewPane, controlsPane],
              );
            }
            return Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.l,
              children: [
                Expanded(flex: 6, child: previewPane),
                Expanded(flex: 4, child: controlsPane),
              ],
            );
          },
        ),
      ],
    );
  }
}

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';

/// Camera Look screen (`CameraLook.png`, always dark): backgrounds, filters, touch-up, tracking.
class CameraLookScreen extends ConsumerWidget {
  const CameraLookScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final settings =
        state.roles[state.me.id]?[RoleId.camera]?.settings ?? const <String, Object?>{};

    final background = settings['background'] as String? ?? 'blur';
    final blur = ((settings['blur'] as num?)?.toDouble() ?? 0.5) * 100;
    final filter = settings['filter'] as String? ?? 'warm';
    final skinSmooth = ((settings['skin_smooth'] as num?)?.toDouble() ?? 0.2) * 100;
    final faceLight = ((settings['face_light'] as num?)?.toDouble() ?? 0.45) * 100;
    final follow = settings['follow'] as bool? ?? true;
    final eyeContact = settings['eye_contact'] as bool? ?? false;
    final gestureZoom = settings['gesture_zoom'] as bool? ?? false;

    void update(Map<String, Object?> patch) {
      core.run(ChangeRole(state.me.id, RoleId.camera, patch));
    }

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: 'Look',
            children: [
              // Processed picture preview card
              ClipRRect(
                borderRadius: BorderRadius.circular(YfRadii.picture),
                child: AspectRatio(
                  aspectRatio: 1.08,
                  child: Container(
                    color: p.raised,
                    alignment: Alignment.center,
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      spacing: YfSpace.s,
                      children: [
                        YfBadge(Ph.sparkle, size: 56, filled: background != 'none'),
                        Text(
                          background == 'none' ? 'Original picture' : 'Processed on PC',
                          style: YfType.strong.copyWith(color: p.ink),
                        ),
                      ],
                    ),
                  ),
                ),
              ),
              const YfSection('Background'),
              YfChips<String>(
                choices: const [
                  YfChoice('none', 'My room'),
                  YfChoice('blur', 'Blur'),
                  YfChoice('beach', 'Beach'),
                  YfChoice('green', 'Green screen'),
                  YfChoice('photo', 'Your photo'),
                ],
                value: background,
                onChanged: (v) => update({'background': v}),
              ),
              if (background == 'blur')
                YfCard(
                  child: YfSliderRow(
                    label: 'Blur',
                    icon: Ph.drop,
                    value: blur.clamp(0, 100),
                    onChanged: (v) => update({'blur': v / 100}),
                  ),
                ),
              const YfSection('Filter'),
              YfChips<String>(
                scroll: true,
                choices: const [
                  YfChoice('none', 'None'),
                  YfChoice('warm', 'Warm'),
                  YfChoice('cool', 'Cool'),
                  YfChoice('mono', 'Mono'),
                  YfChoice('film', 'Film'),
                ],
                value: filter,
                onChanged: (v) => update({'filter': v}),
              ),
              YfCard.rows([
                YfSliderRow(
                  label: 'Skin smooth',
                  icon: Ph.sparkle,
                  value: skinSmooth.clamp(0, 100),
                  onChanged: (v) => update({'skin_smooth': v / 100}),
                ),
                YfSliderRow(
                  label: 'Face light',
                  icon: Ph.lightbulb,
                  value: faceLight.clamp(0, 100),
                  onChanged: (v) => update({'face_light': v / 100}),
                ),
              ]),
              YfCard.rows([
                YfSwitchRow(
                  icon: Ph.cornersOut,
                  title: 'Follow my face',
                  detail: 'Keeps you centred when you move',
                  value: follow,
                  onChanged: (v) => update({'follow': v}),
                ),
                YfSwitchRow(
                  icon: Ph.eye,
                  title: 'Look at the lens',
                  detail: 'Corrects your eye line',
                  value: eyeContact,
                  onChanged: (v) => update({'eye_contact': v}),
                ),
                YfSwitchRow(
                  icon: Ph.handPeace,
                  title: 'Gesture zoom',
                  detail: 'Show two fingers to zoom',
                  value: gestureZoom,
                  onChanged: (v) => update({'gesture_zoom': v}),
                ),
              ]),
            ],
          );
        },
      ),
    );
  }
}

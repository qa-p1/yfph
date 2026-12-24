import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/models.dart';

import 'package:yfph/phone/camera/camera_picture.dart';
import 'package:yfph/ui/camera_parts.dart';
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
                child: LookPicture(
                  id: ref.live.me.id,
                  meanwhile: CameraPicture(front: _front(set)),
                ),
              ),
            ),
            if (ref.myRole(RoleId.camera).run == RoleRun.off)
              YfPrimaryButton(
                label: 'Turn the camera on',
                icon: Ph.videoCamera,
                onTap: () => unawaited(ref.startRole(context, RoleId.camera)),
              ),
            const YfSection('Background'),
            BackgroundChips(value: background, onChanged: (v) => change({'background': v})),
            if (own.isNotEmpty && background == own)
              YfQuietButton(
                label: 'Choose another photo',
                icon: Ph.image,
                onPage: true,
                onTap: () =>
                    unawaited(pickBackground(context, ref, (v) => change({'background': v}))),
              ),
            if (background == 'blur') YfCard(child: part(Ph.drop, 'Blur', 'blur')),
            const YfSection('Filter'),
            YfChips<String>(
              scroll: true,
              choices: cameraFilters,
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
}

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/phone/camera/camera_picture.dart';
import 'package:yfph/ui/parts.dart';

/// A call with one thumb (`Meeting.png`, always dark).
class MeetingScreen extends ConsumerWidget {
  const MeetingScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.read(coreProvider);
    final s = ref.live;
    final cam = ref.myRole(RoleId.camera);
    final mic = ref.myRole(RoleId.mic);
    final look = ref.roleSettings(RoleId.camera);
    final on = cam.run == RoleRun.on || cam.run == RoleRun.starting;
    final live = mic.run == RoleRun.on || mic.run == RoleRun.starting;
    final muted = mic.settings.yes('muted');
    final front = look.str('lens', 'front') != 'back';
    final blurred = look['background'] == 'blur';
    final pc = s.devices.where((d) => d.kind.isComputer && d.active).firstOrNull;
    final call = ref.watch(shortcutBookProvider).value?.inFront(s.computer);
    final keys = call?.on(pc?.kind) ?? const <String, List<int>>{};
    final (hand, leave) = (keys['hand'], keys['leave']);
    final compact = hand != null || leave != null;
    void press(List<int> codes) => core.input(ComboInput(codes));

    return DarkPage(
      builder: (context) {
        final p = context.yf;
        return YfPage(
          title: 'Meeting',
          actions: [
            if (cam.usedBy != null || (leave != null && call != null))
              YfLive('In ${cam.usedBy ?? call!.name}')
            else if (on || live)
              const YfLive('Live'),
          ],
          children: [
            ClipRRect(
              borderRadius: BorderRadius.circular(YfRadii.picture),
              child: AspectRatio(
                aspectRatio: 1.05,
                child: Stack(
                  fit: StackFit.expand,
                  children: [
                    if (on)
                      CameraPicture(front: front)
                    else
                      ColoredBox(
                        color: p.surface,
                        child: Center(
                          child: YfQuietButton(
                            label: 'Turn the camera on',
                            icon: Ph.videoCamera,
                            onTap: () => unawaited(ref.startRole(context, RoleId.camera)),
                          ),
                        ),
                      ),
                    if (on)
                      Positioned(
                        left: YfSpace.m,
                        right: YfSpace.m,
                        bottom: YfSpace.m,
                        child: Wrap(
                          spacing: YfSpace.s,
                          runSpacing: YfSpace.xs,
                          children: [
                            YfPill(
                              '${look.num0('res', 1080).toInt()}p, '
                              '${look.num0('fps', 30).toInt()} fps',
                              onPicture: true,
                            ),
                            if (pc?.pingMs case final ms?) YfPill('$ms ms', onPicture: true),
                          ],
                        ),
                      ),
                  ],
                ),
              ),
            ),
            if (live)
              MuteButton(
                muted: muted,
                enabled: true,
                compact: compact,
                onTap: () => ref.setRole(RoleId.mic, {'muted': !muted}),
              )
            else
              YfPrimaryButton(
                label: 'Turn the mic on',
                icon: Ph.microphone,
                onTap: () => unawaited(ref.startRole(context, RoleId.mic, {'muted': false})),
              ),
            Row(
              spacing: YfSpace.cards,
              children: [
                for (final (label, icon, tap) in [
                  (
                    'Flip',
                    Ph.cameraRotate,
                    () => ref.setRole(RoleId.camera, {'lens': front ? 'back' : 'front'}),
                  ),
                  (
                    blurred ? 'Sharp' : 'Blur',
                    Ph.person,
                    () => ref.setRole(RoleId.camera, {'background': blurred ? 'none' : 'blur'}),
                  ),
                  ('Voice', Ph.maskHappy, () => unawaited(context.push('/voice'))),
                ])
                  Expanded(
                    child: YfQuietButton(label: label, icon: icon, onPage: true, onTap: tap),
                  ),
              ],
            ),
            if (compact)
              YfCard.rows([
                if (hand != null)
                  YfRow(
                    icon: Ph.handWaving,
                    title: 'Raise hand',
                    detail: 'Sends the ${call!.name} shortcut',
                    onTap: () => press(hand),
                  ),
                if (leave != null)
                  YfRow(
                    icon: Ph.phoneDisconnect,
                    title: 'Leave call',
                    detail: 'Turns everything off too',
                    onTap: () async {
                      press(leave);
                      final stop = s.runningPreset == null ? const StopAll() : const StopPreset();
                      if (await tryIt(context, () => core.run(stop)) && context.mounted) {
                        unawaited(Navigator.of(context).maybePop());
                      }
                    },
                  ),
              ]),
          ],
        );
      },
    );
  }
}

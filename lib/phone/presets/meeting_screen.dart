import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// One-thumb live Meeting screen (`Meeting.png`, always dark).
class MeetingScreen extends ConsumerWidget {
  const MeetingScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final myRoles = state.roles[state.me.id] ?? const <RoleId, RoleStatus>{};
    final cam = myRoles[RoleId.camera];
    final mic = myRoles[RoleId.mic];

    final muted = mic?.settings['muted'] as bool? ?? false;
    final lens = cam?.settings['lens'] as String? ?? 'front';
    final blurred = cam?.settings['background'] == 'blur';
    final res = (cam?.settings['res'] as num?)?.toInt() ?? 1080;
    final fps = (cam?.settings['fps'] as num?)?.toInt() ?? 30;
    final callApp = state.computer?.frontAppName;
    final knownCallApp = callApp != null && callApp.isNotEmpty;

    return Theme(
      data: yfTheme(YfBrand.yfph.dark),
      child: Builder(
        builder: (context) {
          final p = context.yf;
          return YfPage(
            title: 'Meeting',
            actions: [if (knownCallApp) YfLive('In $callApp') else const YfLive('Live')],
            children: [
              // Camera preview card with onPicture pills
              ClipRRect(
                borderRadius: BorderRadius.circular(YfRadii.picture),
                child: AspectRatio(
                  aspectRatio: 1.05,
                  child: Stack(
                    fit: StackFit.expand,
                    children: [
                      Container(
                        color: p.raised,
                        alignment: Alignment.center,
                        child: Column(
                          mainAxisAlignment: MainAxisAlignment.center,
                          spacing: YfSpace.s,
                          children: [
                            YfBadge(Ph.videoCamera, size: 56, filled: true),
                            Text(
                              blurred ? 'Background blurred' : 'Camera live',
                              style: YfType.strong.copyWith(color: p.ink),
                            ),
                          ],
                        ),
                      ),
                      Positioned(
                        left: YfSpace.m,
                        bottom: YfSpace.m,
                        child: Wrap(
                          spacing: YfSpace.s,
                          children: [
                            YfPill('${res}p, $fps fps', onPicture: true),
                            YfPill('${state.me.pingMs ?? 28} ms', onPicture: true),
                          ],
                        ),
                      ),
                    ],
                  ),
                ),
              ),
              // Big one-thumb MuteButton (grows taller when call app actions are hidden)
              MuteButton(
                muted: muted,
                enabled: true,
                compact: knownCallApp,
                onTap: () => core.run(ChangeRole(state.me.id, RoleId.mic, {'muted': !muted})),
              ),
              // Quick controls: Flip, Blur, Voice
              Row(
                spacing: YfSpace.cards,
                children: [
                  Expanded(
                    child: YfQuietButton(
                      label: 'Flip',
                      icon: Ph.cameraRotate,
                      onPage: true,
                      onTap: () => core.run(
                        ChangeRole(state.me.id, RoleId.camera, {
                          'lens': lens == 'front' ? 'back' : 'front',
                        }),
                      ),
                    ),
                  ),
                  Expanded(
                    child: YfQuietButton(
                      label: 'Blur',
                      icon: Ph.person,
                      onPage: true,
                      onTap: () => core.run(
                        ChangeRole(state.me.id, RoleId.camera, {
                          'background': blurred ? 'none' : 'blur',
                        }),
                      ),
                    ),
                  ),
                  Expanded(
                    child: YfQuietButton(
                      label: 'Voice',
                      icon: Ph.maskHappy,
                      onPage: true,
                      onTap: () => context.push('/voice'),
                    ),
                  ),
                ],
              ),
              // Raise hand & Leave call hidden when call app is unknown
              if (knownCallApp)
                YfCard.rows([
                  YfRow(
                    icon: Ph.handWaving,
                    title: 'Raise hand',
                    detail: 'Sends the $callApp shortcut',
                    onTap: () => core.input(const ComboInput([0xE2, 0x1C])),
                  ),
                  YfRow(
                    icon: Ph.phoneDisconnect,
                    title: 'Leave call',
                    detail: 'Turns everything off too',
                    onTap: () async {
                      core.input(const ComboInput([0xE2, 0x14]));
                      await core.run(const StopAll());
                      if (context.mounted) Navigator.of(context).maybePop();
                    },
                  ),
                ]),
            ],
          );
        },
      ),
    );
  }
}

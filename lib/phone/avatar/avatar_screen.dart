import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_webrtc/flutter_webrtc.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/media/phone_media.dart';
import 'package:yfph/ui/parts.dart';

/// Somebody else in front of the camera, who moves like the person (`Avatar.png`, always dark).
class AvatarScreen extends ConsumerStatefulWidget {
  const AvatarScreen({super.key});

  @override
  ConsumerState<AvatarScreen> createState() => _AvatarScreenState();
}

class _AvatarScreenState extends ConsumerState<AvatarScreen> {
  static const _sendAs = {'both': 'Both', 'webcam': 'Webcam', 'vtuber': 'Data'};
  late final CoreApi _core = ref.read(coreProvider);

  /// How much of a new avatar is on the computer, while it goes there.
  double? _sending;

  void _set(String key, Object? value) => ref.setRole(RoleId.avatar, {key: value});

  Future<void> _import() async {
    // Phones do not know what a .vrm file is, so all files are shown and the computer looks inside.
    final f = await pickFile();
    if (f == null || !mounted) return;
    setState(() => _sending = 0);
    await tryIt(context, () async {
      final up = await sendFile(
        _core,
        f.bytes,
        onDone: (d) {
          if (mounted) setState(() => _sending = d);
        },
      );
      final got = await _core.ask(
        'avatar.import',
        {'upload': up, 'name': f.name},
        '',
        const Duration(minutes: 1),
      );
      _set('model', 'file:${got.str('name')}');
    });
    if (mounted) setState(() => _sending = null);
  }

  Future<void> _remove(String name) async {
    final yes = await ask(
      context,
      title: 'Remove $name?',
      detail: 'The file on your computer that yfph made goes away. Your own copy stays.',
      yes: 'Remove',
    );
    if (!yes || !mounted) return;
    _set('model', 'fox');
    await tryIt(context, () => _core.ask('avatar.remove', {'name': name}));
  }

  @override
  Widget build(BuildContext context) => DarkPage(builder: _page);

  Widget _page(BuildContext context) {
    final p = context.yf;
    final pc = ref.watch(reachableProvider);
    final role = ref.myRole(RoleId.avatar);
    final s = ref.roleSettings(RoleId.avatar);
    final v = ref.watch(topicProvider('avatar')) ?? const <String, Object?>{};
    final own = v.strings('own');
    final now = v.inner('now')?.inner(ref.live.me.id) ?? const {};
    final live = const {RoleRun.on, RoleRun.starting, RoleRun.paused}.contains(role.run);
    final model = s.str('model').isEmpty ? 'fox' : s.str('model');
    final mine = model.startsWith('file:') ? model.substring(5) : null;
    final sendAs = _sendAs.containsKey(s['send_as']) ? s.str('send_as') : 'both';
    final front = s['lens'] != 'back';
    final sending = _sending;

    YfSwitchRow part(IconData icon, String title, String detail, String key, {bool or = true}) =>
        YfSwitchRow(
          icon: icon,
          title: title,
          detail: detail,
          value: s.yes(key, or: or),
          onChanged: (on) => _set(key, on),
        );

    return YfPage(
      title: 'Avatar',
      actions: [if (live) const YfLive('Tracking')],
      bottom: YfPrimaryButton(
        icon: live ? Ph.stop : Ph.smiley,
        label: live ? 'Stop' : 'Start',
        busy: role.run == RoleRun.starting,
        onTap: live
            ? () => ref.stopRole(RoleId.avatar)
            : pc == null
            ? null
            : () => unawaited(ref.startRole(context, RoleId.avatar)),
      ),
      children: [
        if (role.run == RoleRun.failed && role.problem != null)
          FailureCard(failure: role.problem!)
        else if (role.problem case final problem?)
          SetupCard(failure: problem, setup: 'camera')
        else if (pc == null)
          Text(
            'Your computer draws the avatar. It is not connected.',
            style: YfType.body.copyWith(color: p.warn),
          ),
        ClipRRect(
          borderRadius: BorderRadius.circular(YfRadii.picture),
          child: AspectRatio(
            aspectRatio: 350 / 380,
            child: Stack(
              fit: StackFit.expand,
              children: [
                _Stage(model: model, live: role.run == RoleRun.on, front: front),
                if (role.run == RoleRun.on && now.isNotEmpty && !now.yes('here'))
                  const Positioned(
                    left: 12,
                    bottom: 12,
                    child: YfPill('Nobody in the picture', icon: Ph.user, onPicture: true),
                  ),
              ],
            ),
          ),
        ),
        if (now.str('why').isNotEmpty)
          Text(now.str('why'), style: YfType.body.copyWith(color: p.warn)),
        YfChips<String>(
          scroll: true,
          value: model,
          choices: [
            const YfChoice('fox', 'Fox'),
            const YfChoice('robot', 'Robot'),
            const YfChoice('me', 'Just me'),
            for (final n in own) YfChoice('file:$n', n),
            if (mine != null && !own.contains(mine)) YfChoice(model, mine),
            YfChoice(
              '',
              sending == null
                  ? 'Import'
                  : sending < 1
                  ? '${(sending * 100).round()} %'
                  : 'Reading it',
            ),
          ],
          onChanged: (m) {
            if (m.isNotEmpty) return _set('model', m);
            if (sending != null) return;
            if (pc == null) return say(context, 'Connect your computer first.');
            unawaited(_import());
          },
        ),
        YfCard.rows([
          part(Ph.smiley, 'Face', 'Eyes, brows, mouth', 'face'),
          part(Ph.handWaving, 'Hands', 'Ten fingers', 'hands'),
          part(Ph.personArmsSpread, 'Whole body', 'Prop the phone 2 m away', 'body', or: false),
        ]),
        YfCard.rows([
          YfRow(
            icon: Ph.plugsConnected,
            title: 'Send as',
            detail: 'Webcam, or data for VTuber apps',
            trailing: YfPill(_sendAs[sendAs]!, accent: true),
            onTap: () {
              final all = _sendAs.keys.toList();
              _set('send_as', all[(all.indexOf(sendAs) + 1) % all.length]);
            },
          ),
          YfRow(
            icon: Ph.cameraRotate,
            title: 'Camera',
            trailing: YfPill(front ? 'Front' : 'Back', accent: true),
            onTap: () => _set('lens', front ? 'back' : 'front'),
          ),
          if (mine != null)
            YfRow(icon: Ph.trash, title: 'Remove $mine', onTap: () => unawaited(_remove(mine))),
        ]),
        if (sendAs != 'webcam')
          Text(
            'In VSeeFace, Warudo or VNyan, receive VMC on port ${v.num0('port', 39539).round()}.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
      ],
    );
  }
}

/// What the computer draws, and before that how the avatar looks at rest.
class _Stage extends ConsumerWidget {
  const _Stage({required this.model, required this.live, required this.front});

  final String model;
  final bool live;
  final bool front;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final rest = switch (model) {
      'fox' || 'robot' => Image.asset(
        'assets/avatars/$model.png',
        fit: BoxFit.cover,
        semanticLabel: model == 'fox' ? 'A fox' : 'A robot',
      ),
      'me' => const SamplePicture(),
      _ => _OwnPicture(key: ValueKey(model), name: model.replaceFirst('file:', '')),
    };
    final player = ref.watch(phoneMediaProvider)?.avatar.mask;
    if (player == null || !live) return rest;
    return ListenableBuilder(
      listenable: Listenable.merge([player.picture, player.size]),
      builder: (context, _) => switch (player.picture.value) {
        null => rest,
        // Like a mirror, as people expect when they look at themselves.
        final view => RTCVideoView(
          view,
          mirror: front,
          objectFit: RTCVideoViewObjectFit.RTCVideoViewObjectFitCover,
          filterQuality: FilterQuality.medium,
        ),
      },
    );
  }
}

/// A picture of an avatar that the person brought. The computer made it when the file came.
class _OwnPicture extends ConsumerStatefulWidget {
  const _OwnPicture({super.key, required this.name});

  final String name;

  @override
  ConsumerState<_OwnPicture> createState() => _OwnPictureState();
}

class _OwnPictureState extends ConsumerState<_OwnPicture> {
  Uint8List? _jpg;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final v = await ref.read(coreProvider).ask('avatar.picture', {'name': widget.name});
      final jpg = base64Decode(v.str('b64'));
      if (mounted && jpg.isNotEmpty) setState(() => _jpg = jpg);
    } catch (_) {
      // Its name says enough.
    }
  }

  @override
  Widget build(BuildContext context) {
    final jpg = _jpg;
    if (jpg != null) {
      return Image.memory(jpg, fit: BoxFit.cover, semanticLabel: widget.name);
    }
    final p = context.yf;
    return ColoredBox(
      color: p.surface,
      child: Column(
        mainAxisAlignment: MainAxisAlignment.center,
        spacing: YfSpace.m,
        children: [
          Icon(Ph.user, size: 44, color: p.inkFaint),
          Text(widget.name, style: YfType.heading.copyWith(color: p.inkSoft)),
        ],
      ),
    );
  }
}

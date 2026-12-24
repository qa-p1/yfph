import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/desk/input/edge_card.dart';
import 'package:yfph/desk/input/hotkey_card.dart';
import 'package:yfph/desk/on_phone.dart';
import 'package:yfph/ui/parts.dart';

/// Keys, mouse, hotkeys and gamepads of this computer (`PCInput.png`).
class PcInputScreen extends ConsumerWidget {
  const PcInputScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = ref.live;
    final setup = s.setup.where((x) => x.id == 'input').firstOrNull;
    final needs = setup != null && setup.state != SetupState.ok;
    return YfPage(
      title: 'Keys and mouse',
      back: false,
      maxWidth: 1120,
      actions: [if (!needs) const YfPill('Phone keyboard and touchpad ready', accent: true)],
      children: [
        if (needs)
          SetupCard(
            setup: 'input',
            failure: AppFailure(FailureCode.needsSetup, setup.why, fix: 'Set up'),
          ),
        LayoutBuilder(
          builder: (context, c) {
            const edge = EdgeCard(), keys = HotkeyCard(), pads = _Gamepads(), touch = _Touchpad();
            if (c.maxWidth < 740) {
              return const Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.cards,
                children: [edge, keys, pads, touch],
              );
            }
            Widget column(List<Widget> all) => Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: YfSpace.cards,
                children: all,
              ),
            );
            return Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: YfSpace.cards,
              children: [
                column([edge, pads]),
                column([keys, touch]),
              ],
            );
          },
        ),
      ],
    );
  }
}

/// The phones that are controllers now.
class _Gamepads extends ConsumerWidget {
  const _Gamepads();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final s = ref.live;
    final players = [
      for (final d in s.devices)
        if (s.roles[d.id]?[RoleId.gamepad]?.run == RoleRun.on) d,
    ];
    final free = s.devices
        .where(
          (d) =>
              d.kind.isPhone && d.link == LinkStatus.connected && !players.any((x) => x.id == d.id),
        )
        .toList();
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Gamepads', style: YfType.title.copyWith(color: p.ink)),
          if (players.isEmpty)
            Text(
              'Open Gamepad on a phone, and it plays here. Up to four phones can play together.',
              style: YfType.body.copyWith(color: p.inkSoft),
            ),
          for (final (i, d) in players.indexed)
            YfRow(
              icon: _layout(s, d) == 'wheel' ? Ph.steeringWheel : Ph.gameController,
              title: 'Player ${i + 1}, ${d.name}',
              detail: _name(_layout(s, d)),
              trailing: const YfPill('Connected', accent: true),
            ),
          for (final d in free.take(2))
            YfQuietButton(
              label: 'Open the gamepad on ${d.name}',
              icon: Ph.gameController,
              onTap: () => unawaited(openOnPhone(context, ref.read(coreProvider), d, 'gamepad')),
            ),
          if (s.me.kind == DeviceKind.macos)
            Text(
              'A Mac lets no app add a controller, so the phone presses keys here: W A S D, Space, '
              'and the mouse for the right stick.',
              style: YfType.caption.copyWith(color: p.inkSoft),
            )
          else
            YfSwitchRow(
              icon: Ph.joystick,
              title: 'Show as an Xbox-style controller',
              detail: ref.kept('gamepad_keys', false)
                  ? 'Off: it presses W A S D, Space and moves the mouse'
                  : 'Games see a real controller',
              value: !ref.kept('gamepad_keys', false),
              onChanged: (v) {
                ref.keep('gamepad_keys', !v);
                if (players.isNotEmpty) say(context, 'From the next time a gamepad opens');
              },
            ),
        ],
      ),
    );
  }

  static String _layout(CoreState s, Device d) =>
      s.roles[d.id]?[RoleId.gamepad]?.settings.str('layout') ?? '';

  static String _name(String layout) => switch (layout) {
    '' || 'gamepad' => 'Gamepad',
    'one_hand' => 'One hand',
    final l => l[0].toUpperCase() + l.substring(1).replaceAll('_', ' '),
  };
}

/// How the touchpad of the phone in use feels.
class _Touchpad extends ConsumerStatefulWidget {
  const _Touchpad();

  @override
  ConsumerState<_Touchpad> createState() => _TouchpadState();
}

class _TouchpadState extends ConsumerState<_Touchpad> {
  Map<String, Object?>? _feel;
  String? _of;

  Device? _phone(CoreState s) {
    final all = s.devices.where((d) => d.kind.isPhone && d.link == LinkStatus.connected).toList();
    return all.where((d) => d.active).firstOrNull ?? all.firstOrNull;
  }

  Future<void> _ask(String id) async {
    try {
      final v = await ref.read(coreProvider).ask('touchpad.feel', const {}, id);
      if (mounted && _of == id) setState(() => _feel = v);
    } on AppFailure {
      // It went away. The next one that comes is asked again.
      if (mounted && _of == id) setState(() => _of = null);
    }
  }

  void _set(Map<String, Object?> patch) {
    final id = _of;
    if (id == null) return;
    setState(() => _feel = {...?_feel, ...patch});
    ref.read(coreProvider).hint('touchpad.feel', patch, id);
  }

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final s = ref.live;
    final phone = _phone(s);
    if (phone?.id != _of) {
      _of = phone?.id;
      _feel = null;
      if (phone != null) scheduleMicrotask(() => _ask(phone.id));
    }
    final feel = _feel;
    final linux = s.me.kind == DeviceKind.linux;
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Phone touchpad', style: YfType.title.copyWith(color: p.ink)),
          if (phone == null)
            Text(
              'Connect a phone to change how its touchpad feels.',
              style: YfType.body.copyWith(color: p.inkSoft),
            )
          else if (feel == null)
            const SizedBox(height: 96, child: Center(child: CircularProgressIndicator()))
          else ...[
            for (final (key, label) in const [('speed', 'Speed'), ('scroll', 'Scrolling')])
              LiveSlider(
                label: label,
                value: (feel.num0(key, 1) * 40).clamp(16, 100).toDouble(),
                min: 16,
                onMoving: (v) => _set({key: v / 40}),
                onChanged: (v) => _set({key: v / 40}),
              ),
            YfSwitchRow(
              icon: Ph.arrowsDownUp,
              title: 'Natural scrolling',
              value: feel.yes('natural', or: true),
              onChanged: (v) => _set({'natural': v}),
            ),
          ],
          if (linux)
            YfSwitchRow(
              icon: Ph.fingerprint,
              title: 'Unlock this PC from my phone',
              detail: 'Under Computer on the phone. It asks for your fingerprint',
              value: ref.kept('unlock_from_phone', false),
              onChanged: (v) => ref.keep('unlock_from_phone', v),
            ),
        ],
      ),
    );
  }
}

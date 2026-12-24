import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/desk/tray/desk_window.dart';
import 'package:yfph/ui/parts.dart';

/// The settings of this computer: starting, the tray, what is set up, devices, looks and backup.
class PcSettingsScreen extends ConsumerStatefulWidget {
  const PcSettingsScreen({super.key});

  @override
  ConsumerState<PcSettingsScreen> createState() => _PcSettingsScreenState();
}

class _PcSettingsScreenState extends ConsumerState<PcSettingsScreen>
    with SettingsActions<PcSettingsScreen> {
  late final DeskWindow? _window = ref.read(deskWindowProvider);
  late bool? _starts = _window?.startsWithComputer;

  /// What is being set up or tried now.
  final _busy = <String>{};

  static IconData _icon(String id) => switch (id) {
    'camera' => Ph.videoCamera,
    'mic' => Ph.microphone,
    'pad' => Ph.gameController,
    'screens' => Ph.monitor,
    _ => Ph.keyboard,
  };

  Future<void> _do(String id, Command c) async {
    setState(() => _busy.add(id));
    await tryIt(context, () => ref.read(coreProvider).run(c));
    if (mounted) setState(() => _busy.remove(id));
  }

  Future<void> _device(Device d) => showYfSheet<void>(
    context,
    builder: (sheet) => Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text(d.name, style: YfType.heading.copyWith(color: sheet.yf.ink)),
        YfCard.rows([
          if (d.kind.isPhone && d.link == LinkStatus.connected)
            YfRow(
              icon: Ph.bellRinging,
              title: 'Ring it',
              onTap: () =>
                  unawaited(tryIt(context, () => ref.read(coreProvider).run(RingDevice(d.id)))),
            ),
          YfRow(
            icon: Ph.pencilSimple,
            title: 'Rename',
            onTap: () async {
              Navigator.of(sheet).pop();
              final name = await askText(
                context,
                title: 'Name',
                yes: 'Save',
                start: d.name,
                max: 40,
              );
              if (name == null || name.trim().isEmpty || !mounted) return;
              await tryIt(
                context,
                () => ref.read(coreProvider).run(RenameDevice(d.id, name.trim())),
              );
            },
          ),
          YfRow(
            icon: Ph.trash,
            title: 'Forget',
            detail: 'It has to be paired again to come back',
            onTap: () async {
              Navigator.of(sheet).pop();
              final yes = await ask(
                context,
                title: 'Forget ${d.name}?',
                detail: 'It can no longer reach this computer.',
                yes: 'Forget',
              );
              if (!yes || !mounted) return;
              await tryIt(context, () => ref.read(coreProvider).run(ForgetDevice(d.id)));
            },
          ),
        ]),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final s = ref.live;
    final size = ref.kept('text_size', 'normal');
    final bar = s.me.kind == DeviceKind.macos ? 'menu bar' : 'tray';

    return YfPage(
      title: 'Settings',
      back: false,
      maxWidth: 860,
      children: [
        const YfSection('This computer'),
        YfCard.rows([
          if (_window == null || _starts != null)
            YfSwitchRow(
              icon: Ph.power,
              title: 'Start with the computer',
              detail: 'Quietly in the $bar, so that your phone finds it',
              value: _starts ?? false,
              onChanged: (v) {
                final ok = _window?.startWithComputer(v) ?? false;
                setState(() => _starts = ok ? v : _window?.startsWithComputer);
                if (!ok) say(context, 'This system did not allow it.');
              },
            ),
          YfSwitchRow(
            icon: Ph.tray,
            title: 'Keep running in the $bar when closed',
            value: ref.kept('keep_in_tray', true),
            onChanged: (v) => ref.keep('keep_in_tray', v),
          ),
        ]),
        if (s.setup.isNotEmpty) ...[
          const YfSection('Set up once'),
          YfCard.rows([
            for (final item in s.setup)
              Row(
                children: [
                  Expanded(
                    child: YfRow(icon: _icon(item.id), title: item.title, detail: item.why),
                  ),
                  if (_busy.contains(item.id))
                    const Padding(
                      padding: EdgeInsets.all(YfSpace.m),
                      child: SizedBox.square(dimension: 20, child: CircularProgressIndicator()),
                    )
                  else if (item.state != SetupState.ok)
                    InlineButton(
                      label: item.state == SetupState.broken ? 'Repair' : 'Set up',
                      primary: true,
                      onTap: () => unawaited(_do(item.id, RunSetup(item.id))),
                    )
                  else ...[
                    if (item.id == 'camera' || item.id == 'mic')
                      InlineButton(
                        label: 'Try it',
                        onTap: () => unawaited(_do(item.id, TestSetup(item.id))),
                      ),
                    YfIconButton(
                      icon: Ph.trash,
                      label: 'Remove ${item.title}',
                      onTap: () async {
                        final yes = await ask(
                          context,
                          title: 'Remove ${item.title}?',
                          detail: 'You can set it up again here at any time.',
                          yes: 'Remove',
                        );
                        if (yes && mounted) await _do(item.id, UndoSetup(item.id));
                      },
                    ),
                  ],
                ],
              ),
          ]),
        ],
        if (s.devices.isNotEmpty) ...[
          const YfSection('Paired devices'),
          YfCard.rows([
            for (final d in s.devices)
              YfRow(
                icon: d.kind.isPhone ? Ph.deviceMobile : Ph.desktop,
                title: d.name,
                detail: d.link == LinkStatus.connected ? 'Connected' : 'Away',
                onTap: () => unawaited(_device(d)),
              ),
          ]),
        ],
        const YfSection('Look'),
        YfSegmented<String>(
          values: const ['system', 'light', 'dark'],
          labels: const ['System', 'Light', 'Dark'],
          value: ref.kept('theme', 'system'),
          onChanged: (v) => ref.keep('theme', v),
        ),
        YfCard.rows([
          YfRow(
            icon: Ph.textAa,
            title: 'Text size',
            detail: (SettingsActions.textSizes[size] ?? SettingsActions.textSizes['normal']!).$1,
            onTap: () => unawaited(
              choose('text_size', 'Text size', Ph.textAa, SettingsActions.textSizes, size),
            ),
          ),
        ]),
        const YfSection('Backup'),
        YfCard.rows([
          YfRow(
            icon: Ph.uploadSimple,
            title: 'Export presets and deck',
            detail: 'One file, any device',
            onTap: () => unawaited(exportBackup()),
          ),
          YfRow(icon: Ph.downloadSimple, title: 'Import', onTap: () => unawaited(importBackup())),
        ]),
        YfCard.rows([
          YfRow(
            icon: Ph.question,
            title: 'Help and fixes',
            detail: '“My webcam isn’t showing up”',
            onTap: () => unawaited(showHelp()),
          ),
          YfRow(
            icon: Ph.info,
            title: 'About',
            detail: 'yfph 1.0, free and open source',
            onTap: () => unawaited(showAbout()),
          ),
        ]),
        YfQuietButton(
          label: 'Quit yfph completely',
          icon: Ph.signOut,
          danger: true,
          onTap: () => unawaited(_window?.quit() ?? ref.read(coreProvider).run(const Quit())),
        ),
        Text(
          'No account. No ads. No tracking.',
          textAlign: TextAlign.center,
          style: YfType.caption.copyWith(color: p.inkSoft),
        ),
      ],
    );
  }
}

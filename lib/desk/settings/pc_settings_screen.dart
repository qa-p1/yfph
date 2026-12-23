import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// Computer Settings page inside `YfShell` (`/desk/settings`): startup, setup helpers, appearance.
class PcSettingsScreen extends ConsumerStatefulWidget {
  const PcSettingsScreen({super.key});

  @override
  ConsumerState<PcSettingsScreen> createState() => _PcSettingsScreenState();
}

class _PcSettingsScreenState extends ConsumerState<PcSettingsScreen> {
  bool _startWithComputer = false;
  bool _keepInTray = true;
  bool _askNew = true;
  String _theme = 'system';

  @override
  Widget build(BuildContext context) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;

    return YfPage(
      title: 'Settings',
      back: false,
      maxWidth: 860,
      children: [
        const YfSection('This computer'),
        YfCard.rows([
          YfSwitchRow(
            icon: Ph.power,
            title: 'Start with computer',
            detail: 'Runs quietly in the tray when you sign in',
            value: _startWithComputer,
            onChanged: (v) {
              setState(() => _startWithComputer = v);
              core.run(SaveSettings({'start_with_computer': v}));
            },
          ),
          YfSwitchRow(
            icon: Ph.tray,
            title: 'Keep running in the tray when closed',
            value: _keepInTray,
            onChanged: (v) {
              setState(() => _keepInTray = v);
              core.run(SaveSettings({'keep_in_tray': v}));
            },
          ),
          YfSwitchRow(
            icon: Ph.lock,
            title: 'Ask before a new phone connects',
            value: _askNew,
            onChanged: (v) {
              setState(() => _askNew = v);
              core.run(SaveSettings({'ask_new': v}));
            },
          ),
        ]),
        if (state.setup.isNotEmpty) ...[
          const YfSection('System setup'),
          YfCard.rows([
            for (final item in state.setup)
              YfRow(
                icon: item.id == 'camera'
                    ? Ph.videoCamera
                    : item.id == 'mic'
                    ? Ph.microphone
                    : Ph.keyboard,
                title: item.title,
                detail: item.why,
                trailing: item.state == SetupState.ok
                    ? const YfPill('Ready', accent: true)
                    : InlineButton(
                        label: 'Set up',
                        primary: true,
                        onTap: () => core.run(RunSetup(item.id)),
                      ),
              ),
          ]),
        ],
        const YfSection('Look'),
        YfSegmented<String>(
          values: const ['system', 'light', 'dark'],
          labels: const ['System', 'Light', 'Dark'],
          value: _theme,
          onChanged: (v) {
            setState(() => _theme = v);
            core.run(SaveSettings({'theme': v}));
          },
        ),
        YfQuietButton(
          label: 'Quit yfph completely',
          icon: Ph.signOut,
          danger: true,
          onTap: () => core.run(const Quit()),
        ),
      ],
    );
  }
}

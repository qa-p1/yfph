import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/fake_core.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/ui/parts.dart';

/// All built-in and custom presets (`Presets.png`).
class PresetsScreen extends ConsumerWidget {
  const PresetsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final state = ref.watch(stateProvider).value ?? core.now;
    final builtIns = state.presets.where((p) => p.builtIn).toList();
    final custom = state.presets.where((p) => !p.builtIn).toList();

    return YfPage(
      title: 'Presets',
      actions: [
        YfIconButton(
          icon: PhBold.plus,
          label: 'New preset',
          filled: true,
          onTap: () => context.push('/presets/new'),
        ),
      ],
      children: [
        Text('One tap sets up everything.', style: YfType.body.copyWith(color: context.yf.inkSoft)),
        for (final preset in builtIns)
          _PresetCard(
            preset: preset,
            running: state.runningPreset == preset.id,
            onTap: () => _start(context, core, preset),
            onLongPress: () => _openMenu(context, core, state, preset),
          ),
        const YfSection('Yours'),
        for (final preset in custom)
          _PresetCard(
            preset: preset,
            running: state.runningPreset == preset.id,
            onTap: () => _start(context, core, preset),
            onLongPress: () => _openMenu(context, core, state, preset),
          ),
        YfQuietButton(
          label: 'Make your own',
          icon: Ph.plus,
          onPage: true,
          onTap: () => context.push('/presets/new'),
        ),
      ],
    );
  }

  Future<void> _start(BuildContext context, CoreApi core, Preset preset) async {
    await core.run(StartPreset(preset.id));
    if (!context.mounted) return;
    if (preset.id == 'meeting') context.push('/meeting');
  }

  Future<void> _openMenu(BuildContext context, CoreApi core, CoreState state, Preset preset) async {
    await showYfSheet<void>(
      context,
      builder: (ctx) => Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text(preset.name, style: YfType.heading.copyWith(color: ctx.yf.ink)),
          YfQuietButton(
            label: 'Edit',
            icon: Ph.pencilSimple,
            onTap: () {
              Navigator.of(ctx).pop();
              context.push('/presets/${preset.id}');
            },
          ),
          YfQuietButton(
            label: 'Copy',
            icon: Ph.copy,
            onTap: () {
              Navigator.of(ctx).pop();
              final copy = preset.copyWith(
                id: '${preset.id}_copy_${DateTime.now().millisecondsSinceEpoch}',
                name: '${preset.name} copy',
                builtIn: false,
              );
              core.run(SavePresets([...state.presets, copy]));
            },
          ),
          if (preset.builtIn)
            YfQuietButton(
              label: 'Reset to default',
              icon: Ph.arrowCounterClockwise,
              onTap: () {
                Navigator.of(ctx).pop();
                final def = FakeCore.prototypePresets().where((p) => p.id == preset.id).firstOrNull;
                if (def != null) {
                  core.run(SavePresets([for (final p in state.presets) p.id == def.id ? def : p]));
                }
              },
            )
          else
            YfQuietButton(
              label: 'Delete',
              icon: Ph.trash,
              danger: true,
              onTap: () async {
                Navigator.of(ctx).pop();
                final ok = await ask(
                  context,
                  title: 'Delete ${preset.name}?',
                  detail: 'This preset will be removed.',
                  yes: 'Delete',
                  danger: true,
                );
                if (ok) {
                  await core.run(
                    SavePresets([
                      for (final p in state.presets)
                        if (p.id != preset.id) p,
                    ]),
                  );
                }
              },
            ),
        ],
      ),
    );
  }
}

class _PresetCard extends StatelessWidget {
  const _PresetCard({
    required this.preset,
    required this.running,
    required this.onTap,
    required this.onLongPress,
  });

  final Preset preset;
  final bool running;
  final VoidCallback onTap;
  final VoidCallback onLongPress;

  @override
  Widget build(BuildContext context) {
    final detail = preset.roles.map((r) => roleMetas[r.role]?.title ?? r.role.wire).join(', ');
    return YfPress(
      onTap: onTap,
      onLongPress: onLongPress,
      radius: YfRadii.card,
      color: running ? context.yf.accentSoft : context.yf.surface,
      child: Padding(
        padding: const EdgeInsets.all(YfSpace.l),
        child: YfRow(
          icon: iconByName(preset.icon),
          title: preset.name,
          detail: detail.isEmpty ? 'No roles yet' : detail,
          trailing: running
              ? const YfLive('On')
              : Icon(Ph.caretRight, size: 16, color: context.yf.inkFaint),
        ),
      ),
    );
  }
}

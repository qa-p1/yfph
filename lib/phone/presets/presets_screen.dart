import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/commands.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/preset_edit.dart';
import 'package:yfph/ui/preset_parts.dart';

/// Turns on everything of a preset and opens the page to be on. The one that runs only opens.
Future<void> usePreset(BuildContext context, WidgetRef ref, Preset p) async {
  final core = ref.read(coreProvider);
  if (p.roles.isEmpty) return say(context, 'Nothing turns on yet. Hold it to change it.');
  if (core.now.runningPreset != p.id && !await tryIt(context, () => core.run(StartPreset(p.id)))) {
    return;
  }
  final page = presetPage(p);
  if (page != null && context.mounted) unawaited(context.push(page));
}

/// All presets (`Presets.png`).
class PresetsScreen extends ConsumerWidget {
  const PresetsScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final s = ref.live;
    final own = [
      for (final x in s.presets)
        if (!x.builtIn) x,
    ];
    Widget card(Preset x) => _PresetCard(
      preset: x,
      running: s.runningPreset == x.id,
      onTap: () => unawaited(usePreset(context, ref, x)),
      onMenu: () => unawaited(_menu(context, ref, x)),
    );
    return YfPage(
      title: 'Presets',
      actions: [
        YfIconButton(
          icon: Ph.plus,
          label: 'New preset',
          color: p.accent,
          iconColor: p.onAccent,
          onTap: () => unawaited(context.push('/presets/new')),
        ),
      ],
      children: [
        Text('One tap sets up everything.', style: YfType.body.copyWith(color: p.inkSoft)),
        for (final x in s.presets)
          if (x.builtIn) card(x),
        const YfSection('Yours'),
        for (final x in own) card(x),
        YfQuietButton(
          label: 'Make your own',
          icon: Ph.plus,
          onPage: true,
          onTap: () => unawaited(context.push('/presets/new')),
        ),
      ],
    );
  }

  Future<void> _menu(BuildContext context, WidgetRef ref, Preset x) async {
    final core = ref.read(coreProvider);
    final list = core.now.presets;
    Future<void> save(List<Preset> all) => tryIt(context, () => core.run(SavePresets(all)));
    final running = core.now.runningPreset == x.id;
    final what = await showYfSheet<String>(
      context,
      builder: (ctx) {
        Widget button(String v, String label, IconData icon, {bool danger = false}) =>
            YfQuietButton(
              label: label,
              icon: icon,
              danger: danger,
              onTap: () => Navigator.of(ctx).pop(v),
            );
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Text(x.name, style: YfType.heading.copyWith(color: ctx.yf.ink)),
            if (running) button('end', 'End it', Ph.stop),
            button('edit', 'Edit', Ph.pencilSimple),
            button('copy', 'Copy', Ph.copy),
            if (x.builtIn)
              button('reset', 'As it came', Ph.arrowCounterClockwise)
            else
              button('delete', 'Delete', Ph.trash, danger: true),
          ],
        );
      },
    );
    if (!context.mounted) return;
    switch (what) {
      case 'end':
        await tryIt(context, () => core.run(const StopPreset()));
      case 'edit':
        unawaited(context.push('/presets/${x.id}'));
      case 'copy':
        await save([
          ...list,
          x.copyWith(
            id: 'preset${DateTime.now().millisecondsSinceEpoch}',
            name: '${x.name} 2',
            builtIn: false,
          ),
        ]);
      case 'reset':
        final all = await ref.read(builtInPresetsProvider.future);
        final came = all.where((p) => p.id == x.id).firstOrNull;
        if (came != null && context.mounted) {
          await save([for (final p in list) p.id == came.id ? came : p]);
        }
      case 'delete':
        final yes = await ask(
          context,
          title: 'Delete ${x.name}?',
          detail: 'What starts it goes too.',
          yes: 'Delete',
          danger: true,
        );
        if (!yes || !context.mounted) return;
        await save([
          for (final p in list)
            if (p.id != x.id) p,
        ]);
        for (final kind in const ['app', 'device', 'tag']) {
          core.hint('auto.remove', {'id': '${x.id}_$kind'});
        }
    }
  }
}

class _PresetCard extends ConsumerWidget {
  const _PresetCard({
    required this.preset,
    required this.running,
    required this.onTap,
    required this.onMenu,
  });

  final Preset preset;
  final bool running;
  final VoidCallback onTap;
  final VoidCallback onMenu;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final names = [for (final r in preset.roles) roleMetas[r.role]?.title ?? r.role.wire];
    final detail = names.isEmpty
        ? 'Nothing turns on yet'
        : [names.first, for (final n in names.skip(1)) n.toLowerCase()].join(', ');
    return YfPress(
      onTap: onTap,
      onLongPress: onMenu,
      radius: YfRadii.card,
      color: running ? p.accentSoft : p.surface,
      child: Padding(
        padding: const EdgeInsets.all(YfSpace.l),
        child: Row(
          spacing: YfSpace.m,
          children: [
            YfBadge(iconByName(preset.icon), size: 44, filled: running),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(preset.name, style: YfType.title.copyWith(color: p.ink)),
                  Text(detail, style: YfType.caption.copyWith(color: p.inkSoft)),
                ],
              ),
            ),
            if (running) const YfLive('On') else Icon(Ph.caretRight, size: 16, color: p.inkFaint),
          ],
        ),
      ),
    );
  }
}

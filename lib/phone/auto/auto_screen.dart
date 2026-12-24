import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:go_router/go_router.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/rules.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/rule_parts.dart';
import 'package:yfph/ui/steps.dart';

/// When this happens, do that (`Auto.png`).
class AutoScreen extends ConsumerWidget {
  const AutoScreen({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    final pc = ref.watch(reachableProvider) != null;
    final v = ref.watch(topicProvider('auto'));
    final words = RuleWords(ref.live, v);
    final rules = [for (final r in v?.maps('rules') ?? const []) Rule.fromJson(r)];
    void add() => unawaited(context.push('/auto/new'));
    return YfPage(
      title: 'Automations',
      actions: [
        if (pc)
          YfIconButton(
            icon: Ph.plus,
            label: 'New automation',
            color: p.accent,
            iconColor: p.onAccent,
            onTap: add,
          ),
      ],
      children: [
        Text('When this happens, do that.', style: YfType.body.copyWith(color: p.inkSoft)),
        if (!pc)
          const YfEmpty(
            icon: Ph.plugs,
            title: 'Your computer is not connected',
            detail: 'It keeps the automations and runs them, also while this phone sleeps.',
          )
        else if (v == null)
          const Center(child: CircularProgressIndicator())
        else ...[
          if (rules.isEmpty)
            YfEmpty(
              icon: Ph.lightning,
              title: 'None yet',
              detail: 'Like: when Zoom opens, start the webcam and the mic.',
              action: YfPrimaryButton(label: 'Make one', icon: Ph.plus, onTap: add),
            ),
          for (final r in rules)
            _RuleCard(
              rule: r,
              words: words,
              onOn: (on) => unawaited(
                tryIt(
                  context,
                  () => core.ask('auto.put', {'rule': r.copyWith(on: on).toJson(words.when(r))}),
                ),
              ),
            ),
          if (rules.isNotEmpty)
            YfQuietButton(
              label: 'What ran',
              icon: Ph.clockCounterClockwise,
              onPage: true,
              onTap: () => unawaited(showRuns(context, v.maps('log'))),
            ),
          const YfSection('Plugins', note: 'Made by anyone'),
          PluginsCard(
            plugins: words.plugins,
            last: [
              YfRow(
                icon: Ph.code,
                title: 'Make your own',
                detail: 'A folder and one small file',
                onTap: () => say(context, 'Open Automations on your computer and press Make one.'),
              ),
            ],
          ),
          Text(
            'Plugins ask before they use your camera, mic or files.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        ],
      ],
    );
  }
}

class _RuleCard extends StatelessWidget {
  const _RuleCard({required this.rule, required this.words, required this.onOn});

  final Rule rule;
  final RuleWords words;
  final ValueChanged<bool> onOn;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    return YfPress(
      radius: YfRadii.card,
      color: p.surface,
      onTap: () => unawaited(context.push('/auto/${rule.id}')),
      child: Padding(
        padding: const EdgeInsets.all(YfSpace.l),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: YfSpace.m,
          children: [
            Row(
              spacing: YfSpace.m,
              children: [
                YfBadge(whenIcon(rule.when), size: 44),
                Icon(Ph.arrowRight, size: 18, color: p.inkSoft),
                YfBadge(
                  rule.then.isEmpty ? Ph.question : stepIcon(rule.then.first),
                  size: 44,
                  filled: true,
                ),
                const Spacer(),
                Semantics(
                  label: '${words.when(rule)} on',
                  child: YfSwitch(value: rule.on, onChanged: onOn),
                ),
              ],
            ),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 2,
              children: [
                Text(words.when(rule), style: YfType.strong.copyWith(color: p.ink)),
                Text(words.then(rule), style: YfType.body.copyWith(color: p.inkSoft)),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

/// One automation, to make or to change.
class AutoEditScreen extends ConsumerStatefulWidget {
  const AutoEditScreen({super.key, required this.id});

  /// `new` for one that is not there yet.
  final String id;

  @override
  ConsumerState<AutoEditScreen> createState() => _AutoEditScreenState();
}

class _AutoEditScreenState extends ConsumerState<AutoEditScreen> {
  Rule? _r;

  @override
  Widget build(BuildContext context) {
    final core = ref.read(coreProvider);
    final v = ref.watch(topicProvider('auto'));
    final words = RuleWords(ref.live, v);
    final isNew = widget.id == 'new';
    final kept = (v?.maps('rules') ?? const []).where((r) => r['id'] == widget.id).firstOrNull;
    _r ??= isNew
        ? Rule(id: 'r${DateTime.now().millisecondsSinceEpoch}')
        : kept == null
        ? null
        : Rule.fromJson(kept);
    final r = _r;
    Future<bool> save() =>
        tryIt(context, () => core.ask('auto.put', {'rule': r!.toJson(words.when(r))}));
    final ready = r != null && r.then.isNotEmpty && r.when.isNotEmpty;
    return YfPage(
      title: isNew ? 'New automation' : 'Automation',
      actions: [
        if (!isNew && r != null)
          YfIconButton(
            icon: Ph.trash,
            label: 'Delete automation',
            onTap: () async {
              final yes = await ask(
                context,
                title: 'Delete this automation?',
                detail: words.when(r),
                yes: 'Delete',
                danger: true,
              );
              if (!yes || !context.mounted) return;
              if (await tryIt(context, () => core.ask('auto.remove', {'id': r.id})) &&
                  context.mounted) {
                unawaited(Navigator.of(context).maybePop());
              }
            },
          ),
      ],
      bottom: r == null
          ? null
          : YfPrimaryButton(
              label: 'Save',
              onTap: !ready
                  ? null
                  : () async {
                      if (await save() && context.mounted) {
                        unawaited(Navigator.of(context).maybePop());
                      }
                    },
            ),
      children: [
        if (r == null)
          v == null && ref.watch(reachableProvider) != null
              ? const Center(child: CircularProgressIndicator())
              : const YfEmpty(
                  icon: Ph.lightningSlash,
                  title: 'It is not here',
                  detail: 'It was deleted, or your computer is not connected.',
                )
        else ...[
          RuleEditor(rule: r, words: words, onChanged: (n) => setState(() => _r = n)),
          if (r.then.isNotEmpty)
            YfQuietButton(
              label: 'Run now',
              icon: Ph.play,
              onPage: true,
              onTap: () async {
                if (!await save() || !context.mounted) return;
                await tryIt(
                  context,
                  () => core.ask('auto.run', {'id': r.id}, '', const Duration(minutes: 5)),
                );
              },
            ),
        ],
      ],
    );
  }
}

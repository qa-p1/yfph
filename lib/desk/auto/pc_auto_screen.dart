import 'dart:async';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/desk/auto/terminal_word.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/rules.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';
import 'package:yfph/ui/rule_parts.dart';
import 'package:yfph/ui/steps.dart';

/// The automations of this computer, its plugins and the command line (`PCAuto.png`).
class PcAutoScreen extends ConsumerStatefulWidget {
  const PcAutoScreen({super.key});

  @override
  ConsumerState<PcAutoScreen> createState() => _PcAutoScreenState();
}

class _PcAutoScreenState extends ConsumerState<PcAutoScreen> {
  String? _open;

  /// A new one, until it can do something.
  Rule? _new;

  CoreApi get _core => ref.read(coreProvider);

  Future<bool> _put(Rule r, RuleWords words) {
    if (r.id == _new?.id) setState(() => _new = r);
    if (r.when.isEmpty || r.then.isEmpty) return Future.value(true);
    return tryIt(context, () => _core.ask('auto.put', {'rule': r.toJson(words.when(r))}));
  }

  void _add() => setState(() {
    _new = Rule(id: 'r${DateTime.now().millisecondsSinceEpoch}');
    _open = _new!.id;
  });

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final v = ref.watch(topicProvider('auto'));
    final words = RuleWords(ref.live, v);
    final saved = [for (final r in v?.maps('rules') ?? const []) Rule.fromJson(r)];
    final fresh = _new;
    final rules = [...saved, if (fresh != null && !saved.any((r) => r.id == fresh.id)) fresh];
    final r = rules.where((r) => r.id == _open).firstOrNull ?? rules.firstOrNull;
    final narrow = MediaQuery.sizeOf(context).width < 640;
    final add = InlineButton(label: 'New automation', icon: Ph.plus, primary: true, onTap: _add);
    return YfPage(
      title: 'Automations',
      back: false,
      maxWidth: 1120,
      actions: [if (!narrow) add],
      children: [
        if (narrow) add,
        if (v == null)
          const Center(child: CircularProgressIndicator())
        else ...[
          if (r == null)
            YfCard(
              child: YfEmpty(
                icon: Ph.lightning,
                title: 'When this happens, do that',
                detail: 'Like: when Zoom opens, start the webcam and the mic.',
                action: YfPrimaryButton(label: 'Make one', icon: Ph.plus, onTap: _add),
              ),
            )
          else
            _Flow(
              key: ValueKey(r.id),
              rule: r,
              words: words,
              onChanged: (n) => unawaited(_put(n, words)),
              onRun: () => unawaited(
                tryIt(
                  context,
                  () => _core.ask('auto.run', {'id': r.id}, '', const Duration(minutes: 5)),
                ),
              ),
              onDelete: () async {
                if (!saved.any((s) => s.id == r.id)) {
                  return setState(() => _new = null);
                }
                final yes = await ask(
                  context,
                  title: 'Delete this automation?',
                  detail: words.when(r),
                  yes: 'Delete',
                  danger: true,
                );
                if (!yes || !context.mounted) return;
                await tryIt(context, () => _core.ask('auto.remove', {'id': r.id}));
                if (mounted) setState(() => _new = null);
              },
            ),
          _Cards([
            if (rules.isNotEmpty)
              YfCard(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: YfSpace.s,
                  children: [
                    Text('Running', style: YfType.heading.copyWith(color: p.ink)),
                    for (final x in rules)
                      YfRow(
                        icon: whenIcon(x.when),
                        title: words.when(x),
                        detail: words.then(x),
                        trailing: Semantics(
                          label: '${words.when(x)} on',
                          child: YfSwitch(
                            value: x.on,
                            onChanged: (on) => unawaited(_put(x.copyWith(on: on), words)),
                          ),
                        ),
                        onTap: () => setState(() => _open = x.id),
                      ),
                    YfQuietButton(
                      label: 'What ran',
                      icon: Ph.clockCounterClockwise,
                      onTap: () => unawaited(showRuns(context, v.maps('log'))),
                    ),
                  ],
                ),
              ),
            Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: YfSpace.s,
              children: [
                PluginsCard(
                  title: 'Plugins',
                  plugins: words.plugins,
                  last: [
                    YfRow(
                      icon: Ph.code,
                      title: 'Make one',
                      detail: 'Folder with one small file',
                      onTap: () => unawaited(tryIt(context, () => _core.ask('plugins.make'))),
                    ),
                    PairRow([
                      YfQuietButton(
                        label: 'Add one',
                        icon: Ph.plus,
                        onTap: () => unawaited(_addPlugin(context)),
                      ),
                      YfQuietButton(
                        label: 'Look again',
                        icon: Ph.arrowClockwise,
                        onTap: () => unawaited(tryIt(context, () => _core.ask('plugins.again'))),
                      ),
                    ]),
                  ],
                ),
              ],
            ),
            const _Tinker(),
          ]),
        ],
      ],
    );
  }

  Future<void> _addPlugin(BuildContext context) async {
    final how = await choose(context, 'Where is the plugin?', const [
      ('zip', 'In a zip file', Ph.fileZip),
      ('folder', 'In a folder', Ph.folder),
    ]);
    if (how == null) return;
    final path = how == 'zip'
        ? (await FilePicker.pickFile(
            dialogTitle: 'Choose the zip',
            type: FileType.custom,
            allowedExtensions: const ['zip'],
          ))?.path
        : (await FilePicker.pickDirectory(dialogTitle: 'Choose the folder with plugin.json'))
              ?.toFilePath();
    if (path == null || !context.mounted) return;
    await tryIt(context, () => _core.ask('plugins.add', {'path': path}));
  }
}

/// One rule from left to right.
class _Flow extends StatefulWidget {
  const _Flow({
    super.key,
    required this.rule,
    required this.words,
    required this.onChanged,
    required this.onRun,
    required this.onDelete,
  });

  final Rule rule;
  final RuleWords words;
  final ValueChanged<Rule> onChanged;
  final VoidCallback onRun;
  final VoidCallback onDelete;

  @override
  State<_Flow> createState() => _FlowState();
}

class _FlowState extends State<_Flow> {
  /// The list below, where everything can be changed.
  late bool _edit = widget.rule.then.isEmpty;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final r = widget.rule;
    final words = widget.words;
    final event = words.event(r.when);
    void edit() => setState(() => _edit = true);
    final boxes = [
      _Box(
        top: 'When',
        icon: whenIcon(r.when),
        title: event.isEmpty ? 'Choose' : event[0].toUpperCase() + event.substring(1),
        detail: 'on this computer',
        onTap: edit,
      ),
      if (r.only.isEmpty)
        _Box(top: 'Only if', icon: Ph.funnel, title: 'Always', detail: 'no condition', onTap: edit)
      else
        for (final c in r.only)
          _Box(
            top: c == r.only.first ? 'Only if' : 'And if',
            icon: onlyIcon(c),
            title: words.only(c),
            onTap: edit,
          ),
      for (final (i, s) in r.then.indexed)
        _Box(
          top: i == 0 ? 'Do' : 'Then',
          icon: stepIcon(s),
          title: words.step(s),
          detail: r.undo && r.ends ? 'until it is over' : '',
          strong: true,
          onTap: edit,
        ),
      if (r.then.isEmpty)
        _Box(top: 'Do', icon: Ph.plus, title: 'Choose', strong: true, onTap: edit),
    ];
    return YfCard(
      padding: const EdgeInsets.all(YfSpace.l),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.l,
        children: [
          LayoutBuilder(
            builder: (context, box) {
              final title = Text(words.when(r), style: YfType.heading.copyWith(color: p.ink));
              final buttons = [
                YfIconButton(
                  icon: _edit ? Ph.check : Ph.pencilSimple,
                  label: _edit ? 'Done' : 'Change it',
                  onTap: () => setState(() => _edit = !_edit),
                ),
                YfIconButton(icon: Ph.trash, label: 'Delete it', onTap: widget.onDelete),
                if (r.then.isNotEmpty && r.when.isNotEmpty)
                  InlineButton(label: 'Run now', icon: Ph.play, onTap: widget.onRun),
              ];
              return box.maxWidth < 560
                  ? Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: YfSpace.s,
                      children: [
                        title,
                        Wrap(spacing: YfSpace.s, children: buttons),
                      ],
                    )
                  : Row(
                      spacing: YfSpace.s,
                      children: [
                        Expanded(child: title),
                        ...buttons,
                      ],
                    );
            },
          ),
          LayoutBuilder(
            builder: (context, box) {
              final columns = (box.maxWidth / 170).floor().clamp(1, 5);
              final per = boxes.length < columns ? boxes.length : columns;
              final w = (box.maxWidth - YfSpace.m * (per - 1)) / per;
              return Wrap(
                spacing: YfSpace.m,
                runSpacing: YfSpace.m,
                children: [
                  for (final b in boxes)
                    SizedBox(
                      width: w,
                      height: MediaQuery.textScalerOf(context).scale(148),
                      child: b,
                    ),
                ],
              );
            },
          ),
          if (_edit) RuleEditor(rule: r, words: words, onChanged: widget.onChanged),
        ],
      ),
    );
  }
}

class _Box extends StatelessWidget {
  const _Box({
    required this.top,
    required this.icon,
    required this.title,
    required this.onTap,
    this.detail = '',
    this.strong = false,
  });

  final String top;
  final IconData icon;
  final String title;
  final String detail;
  final bool strong;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final p = context.yf;
    final ink = strong ? p.onAccent : p.ink;
    final soft = strong ? p.onAccent : p.inkSoft;
    return YfPress(
      radius: YfRadii.card,
      color: strong ? p.accent : p.raised,
      onTap: onTap,
      child: Padding(
        padding: const EdgeInsets.all(YfSpace.l),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(top, style: YfType.caption.copyWith(color: soft)),
            const SizedBox(height: YfSpace.s),
            Icon(icon, size: 28, color: ink),
            const Spacer(),
            Text(
              title,
              maxLines: 2,
              overflow: TextOverflow.ellipsis,
              style: YfType.strong.copyWith(color: ink),
            ),
            if (detail.isNotEmpty)
              Text(
                detail,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: YfType.caption.copyWith(color: soft),
              ),
          ],
        ),
      ),
    );
  }
}

/// Three cards next to each other, or fewer where there is less room.
class _Cards extends StatelessWidget {
  const _Cards(this.all);

  final List<Widget> all;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final n = (box.maxWidth / 300).floor().clamp(1, all.length);
      final w = (box.maxWidth - YfSpace.cards * (n - 1)) / n;
      return Wrap(
        spacing: YfSpace.cards,
        runSpacing: YfSpace.cards,
        children: [for (final c in all) SizedBox(width: w, child: c)],
      );
    },
  );
}

/// The same things from a command line.
class _Tinker extends ConsumerWidget {
  const _Tinker();

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final dark = YfBrand.yfph.dark;
    final preset = ref.live.presets.firstOrNull?.name ?? 'Meeting';
    final word = ref.watch(terminalWordProvider);
    final lines = ['yfph start webcam', 'yfph preset "$preset"', 'yfph mute --toggle'];
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('For tinkerers', style: YfType.heading.copyWith(color: p.ink)),
          Material(
            color: dark.bg,
            borderRadius: BorderRadius.circular(YfRadii.card),
            clipBehavior: Clip.antiAlias,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                for (final l in lines)
                  InkWell(
                    onTap: () {
                      unawaited(
                        Clipboard.setData(ClipboardData(text: l.replaceFirst('yfph', word))),
                      );
                      say(context, 'Copied');
                    },
                    child: Semantics(
                      button: true,
                      label: 'Copy $l',
                      excludeSemantics: true,
                      child: Padding(
                        padding: const EdgeInsets.symmetric(
                          horizontal: YfSpace.l,
                          vertical: YfSpace.s,
                        ),
                        child: Text(
                          l,
                          style: YfType.body.copyWith(
                            color: dark.ink,
                            fontFamily: 'Consolas',
                            fontFamilyFallback: const ['Menlo', 'monospace'],
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
          Text(
            word == 'yfph'
                ? 'Everything here also works from the command line. Click a line to copy it.'
                : 'Everything here also works from the command line. Click a line to copy it, with the '
                      'place of yfph on this computer.',
            style: YfType.caption.copyWith(color: p.inkSoft),
          ),
        ],
      ),
    );
  }
}

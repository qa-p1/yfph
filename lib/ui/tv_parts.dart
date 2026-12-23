import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

/// Works with one TV, and remembers its name for the row on the deck.
Future<void> useTv(BuildContext context, WidgetRef ref, Map<String, Object?> tv) async {
  ref.read(topicProvider('tv').notifier).show({
    'at': tv.str('id'),
    'state': 'opening',
    'why': null,
  });
  ref.keep('tv.last', {'name': tv.str('name')});
  await tryIt(context, () => ref.read(coreProvider).ask('tv.use', {'id': tv.str('id')}));
}

/// The TVs in the network, to choose, add or forget one.
class TvList extends ConsumerWidget {
  const TvList({super.key, this.onChosen});

  final VoidCallback? onChosen;

  Future<void> _add(BuildContext context, WidgetRef ref) async {
    final ip = await askText(
      context,
      title: 'Address of the TV',
      yes: 'Connect',
      hint: '192.168.1.40',
      max: 40,
      keyboard: TextInputType.url,
    );
    if (ip == null || !context.mounted) return;
    final ok = await tryIt(context, () => ref.read(coreProvider).ask('tv.add', {'ip': ip.trim()}));
    if (ok) onChosen?.call();
  }

  Future<void> _forget(BuildContext context, WidgetRef ref, Map<String, Object?> tv) async {
    final yes = await ask(
      context,
      title: 'Forget ${tv.str('name')}?',
      detail: 'It asks again before it lets your computer in.',
      yes: 'Forget it',
    );
    if (!yes || !context.mounted) return;
    await tryIt(context, () => ref.read(coreProvider).ask('tv.forget', {'id': tv.str('id')}));
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final v = ref.watch(topicProvider('tv')) ?? const <String, Object?>{'looking': true};
    final all = v.maps('tvs');
    final looking = v.yes('looking');
    return YfCard.rows([
      for (final tv in all)
        YfRow(
          icon: Ph.television,
          title: tv.str('name'),
          detail: tv.str('kind'),
          trailing: tv.str('id') == v.str('at')
              ? Icon(Ph.check, color: p.accentText, semanticLabel: 'Chosen')
              : tv.yes('known')
              ? YfIconButton(
                  icon: Ph.trash,
                  label: 'Forget ${tv.str('name')}',
                  onTap: () => unawaited(_forget(context, ref, tv)),
                )
              : null,
          onTap: () {
            onChosen?.call();
            unawaited(useTv(context, ref, tv));
          },
        ),
      YfRow(
        icon: Ph.magnifyingGlass,
        title: looking ? 'Looking for TVs' : 'Look again',
        detail: looking
            ? 'They must be on, and in the same network as the computer'
            : all.isEmpty
            ? 'None found. Is the TV on, and in the same network as the computer?'
            : null,
        trailing: looking
            ? const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2))
            : null,
        onTap: looking
            ? null
            : () => unawaited(tryIt(context, () => ref.read(coreProvider).ask('tv.look'))),
      ),
      YfRow(
        icon: Ph.plus,
        title: 'Type its address',
        detail: 'When it does not show up here',
        onTap: () => unawaited(_add(context, ref)),
      ),
    ]);
  }
}

/// Why the chosen TV cannot be used right now, and what to do. Nothing while it is on.
class TvDoor extends ConsumerWidget {
  const TvDoor({super.key, required this.tv});

  final Map<String, Object?> tv;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final core = ref.read(coreProvider);
    Widget card(IconData icon, String title, String text, [Widget? more]) => Semantics(
      liveRegion: true,
      child: YfCard(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: YfSpace.m,
          children: [
            Row(
              spacing: YfSpace.m,
              children: [
                Icon(icon, color: p.accentText),
                Expanded(
                  child: Text(title, style: YfType.title.copyWith(color: p.ink)),
                ),
              ],
            ),
            Text(text, style: YfType.body.copyWith(color: p.inkSoft)),
            ?more,
          ],
        ),
      ),
    );
    return switch (tv.str('state')) {
      'code' => card(
        Ph.lockKey,
        'Type the code on the TV',
        'It shows a code for your computer. This is needed only once.',
        _Code(onCode: (c) => tryIt(context, () => core.ask('tv.code', {'code': c}))),
      ),
      'allow' => card(
        Ph.television,
        'Allow it on the TV',
        'The TV asks whether yfph may use it. Choose Allow with the remote of the TV. This is '
            'needed only once.',
      ),
      'opening' => card(
        Ph.television,
        'Connecting',
        'A TV that was off can take half a minute.',
        const LinearProgressIndicator(),
      ),
      'off' => FailureCard(
        failure: AppFailure(
          FailureCode.linkLost,
          tv.str('why').isEmpty
              ? 'The TV does not answer. It is off, or not in the network of your computer.'
              : tv.str('why'),
          fix: tv.str('why').isEmpty ? 'Turn it on' : 'Try again',
        ),
        onFix: () => tryIt(
          context,
          () => tv.str('why').isEmpty
              ? core.ask('tv.key', {'k': 'power'})
              : core.ask('tv.use', {'id': tv.str('at')}),
        ),
      ),
      _ => const SizedBox.shrink(),
    };
  }
}

/// Codes of TVs have letters as well.
class _Code extends StatefulWidget {
  const _Code({required this.onCode});

  final Future<bool> Function(String code) onCode;

  @override
  State<_Code> createState() => _CodeState();
}

class _CodeState extends State<_Code> {
  final _text = TextEditingController();
  bool _busy = false;

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  Future<void> _go() async {
    final code = _text.text.trim();
    if (code.isEmpty || _busy) return;
    setState(() => _busy = true);
    await widget.onCode(code);
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) => Row(
    spacing: YfSpace.s,
    children: [
      Expanded(
        child: TextField(
          controller: _text,
          autocorrect: false,
          enableSuggestions: false,
          textCapitalization: TextCapitalization.characters,
          textInputAction: TextInputAction.done,
          onSubmitted: (_) => unawaited(_go()),
          decoration: const InputDecoration(labelText: 'Code'),
        ),
      ),
      InlineButton(label: 'Pair', primary: true, onTap: _busy ? null : () => unawaited(_go())),
    ],
  );
}

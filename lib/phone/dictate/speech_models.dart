import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/languages.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/parts.dart';

String _mb(Map<String, Object?> m) => '${m.num0('mb').round()} MB';

String _name(String id) => switch (id) {
  'quick' => 'Quick',
  'better' => 'Better',
  _ => switch (id.split('-')) {
    [final a, final b] => '${languageName(a)} into ${languageName(b)}',
    _ => id,
  },
};

/// One thing to download: how large it is, how far it is, and how to stop or remove it.
class ModelRow extends ConsumerWidget {
  const ModelRow({super.key, required this.model, this.detail, this.trailing, this.onTap});

  final Map<String, Object?> model;
  final String? detail;
  final Widget? trailing;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final id = model.str('id');
    void tell(String topic) =>
        unawaited(tryIt(context, () => ref.read(coreProvider).ask(topic, {'what': id})));
    final (got, why) = (model.num0('got').clamp(0.0, 1.0), model.str('why'));
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        YfRow(
          icon: id.contains('-') ? Ph.translate : Ph.ear,
          title: _name(id),
          detail: model.yes('getting')
              ? '${(got * 100).round()}% of ${_mb(model)}'
              : [?detail, _mb(model)].join(', '),
          onTap: onTap,
          trailing: model.yes('getting')
              ? InlineButton(label: 'Cancel', onTap: () => tell('dictate.cancel'))
              : model.yes('have')
              ? trailing ??
                    YfIconButton(
                      icon: Ph.trash,
                      label: 'Remove ${_name(id)}',
                      onTap: () => tell('dictate.remove'),
                    )
              : InlineButton(
                  label: got > 0 ? 'Go on' : 'Download',
                  primary: true,
                  onTap: () => tell('dictate.get'),
                ),
        ),
        if (model.yes('getting')) LinearProgressIndicator(value: got),
        if (why.isNotEmpty) Text(why, style: YfType.small.copyWith(color: p.warn)),
      ],
    );
  }
}

/// Before the first time: which model, how large, and that nothing is sent.
class SpeechSetup extends ConsumerWidget {
  const SpeechSetup({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final models = ref.watch(topicProvider('dictate'))?.maps('models') ?? const [];
    return YfCard(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.m,
        children: [
          Text('One download first', style: YfType.title.copyWith(color: p.ink)),
          Text(
            'Your computer learns to understand speech, about a hundred languages. After that '
            'everything you say stays on your own devices, also without internet.',
            style: YfType.body.copyWith(color: p.inkSoft),
          ),
          for (final m in models)
            ModelRow(
              model: m,
              detail: m.str('id') == 'quick'
                  ? 'Answers fast on any computer'
                  : 'Fewer mistakes, needs a fast computer',
            ),
        ],
      ),
    );
  }
}

/// A translation that is needed for what was just said.
class MissingPair extends ConsumerWidget {
  const MissingPair({super.key, required this.id});

  final String id;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final all = ref.watch(topicProvider('dictate'))?.maps('pairs') ?? const [];
    final m = all.where((m) => m.str('id') == id).firstOrNull;
    if (m == null) return const SizedBox.shrink();
    return YfCard(
      child: ModelRow(model: m, detail: 'One download'),
    );
  }
}

/// Which model hears, and what was downloaded.
class SpeechModelsSheet extends ConsumerWidget {
  const SpeechModelsSheet({super.key});

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final v = ref.watch(topicProvider('dictate')) ?? const <String, Object?>{};
    final chosen = ref.roleSettings(RoleId.dictate).str('model', 'quick');
    final pairs = v.maps('pairs');
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.m,
      children: [
        Text('Speech models', style: YfType.heading.copyWith(color: p.ink)),
        Text('They are on your computer.', style: YfType.body.copyWith(color: p.inkSoft)),
        for (final m in v.maps('models'))
          ModelRow(
            model: m,
            detail: m.str('id') == chosen && m.yes('have') ? 'In use' : null,
            onTap: m.yes('have') && m.str('id') != chosen
                ? () => ref.setRole(RoleId.dictate, {'model': m.str('id')})
                : null,
          ),
        if (pairs.isNotEmpty) ...[
          Text('Translations', style: YfType.title.copyWith(color: p.ink)),
          for (final m in pairs) ModelRow(model: m),
        ],
      ],
    );
  }
}

import 'dart:async';

import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';
import 'package:yf_kit/yf_kit.dart';
import 'package:yfph/core/core_api.dart';
import 'package:yfph/core/models.dart';
import 'package:yfph/core/talk.dart';
import 'package:yfph/ui/inline_button.dart';
import 'package:yfph/ui/kept.dart';
import 'package:yfph/ui/topic.dart';

/// An icon that fits an app, by its name.
IconData iconForApp(String name) {
  final n = name.toLowerCase();
  bool has(List<String> words) => words.any(n.contains);
  if (has(const ['discord', 'teams', 'slack', 'zoom', 'skype', 'signal', 'whatsapp'])) {
    return Ph.chats;
  }
  if (has(const ['spotify', 'music', 'tidal', 'yfmp', 'rhythmbox', 'foobar'])) return Ph.musicNotes;
  if (has(const ['chrome', 'firefox', 'edge', 'safari', 'brave', 'opera', 'vivaldi'])) {
    return Ph.browser;
  }
  if (has(const ['vlc', 'mpv', 'netflix', 'player', 'video', 'film'])) return Ph.filmSlate;
  if (has(const ['obs', 'stream'])) return Ph.broadcast;
  if (has(const ['game', 'steam', 'craft', 'epic'])) return Ph.gameController;
  if (has(const ['system', 'alert'])) return Ph.bell;
  return Ph.appWindow;
}

/// Volumes of the computer: everything, each app, the speakers to use, and its own mic.
class MixerCard extends ConsumerWidget {
  const MixerCard({super.key, required this.name, this.title = true});

  final String name;
  final bool title;

  Future<void> _pick(BuildContext context, CoreApi core, List<Map<String, Object?>> all) async {
    final id = await showYfSheet<String>(
      context,
      builder: (context) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: YfSpace.s,
        children: [
          Text('Play through', style: YfType.heading.copyWith(color: context.yf.ink)),
          for (final o in all)
            YfRow(
              icon: Ph.speakerHigh,
              title: o.str('name'),
              trailing: o.yes('on') ? const YfPill('Now', accent: true) : null,
              onTap: () => Navigator.of(context).pop(o.str('id')),
            ),
        ],
      ),
    );
    if (id != null && context.mounted) {
      await tryIt(context, () => core.ask('mixer.output', {'id': id}));
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final core = ref.watch(coreProvider);
    final v = ref.watch(topicProvider('mixer'));
    if (ref.watch(reachableProvider) == null) {
      return const YfCard(
        child: YfRow(
          icon: Ph.plugs,
          title: 'No computer connected',
          detail: 'Its volumes show up here when it is.',
          trailing: SizedBox.shrink(),
        ),
      );
    }
    final apps = v?.maps('apps') ?? const <Map<String, Object?>>[];
    final outputs = v?.maps('outputs') ?? const <Map<String, Object?>>[];
    final output = outputs.where((o) => o.yes('on')).firstOrNull;
    final micMuted = v?['mic_muted'];
    void app(Map<String, Object?> a, double x) =>
        core.hint('mixer.app', {'id': a['id'], 'volume': x / 100, 'muted': x < 0.5});
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.blocks,
      children: [
        if (title) YfSection('Mixer', note: name),
        YfCard.rows([
          LiveSlider(
            icon: v?.yes('muted') ?? false ? Ph.speakerSlash : Ph.speakerHigh,
            label: 'Everything',
            labelWidth: 86,
            value: (v?.num0('volume') ?? ref.live.computer?.volume ?? 0) * 100,
            onMoving: (x) => core.hint('mixer.all', {'volume': x / 100}),
            onChanged: (x) => core.hint('mixer.all', {'volume': x / 100}),
          ),
          for (final a in apps)
            LiveSlider(
              key: ValueKey(a['id']),
              icon: iconForApp(a.str('name')),
              label: a.str('name'),
              labelWidth: 86,
              value: a.yes('muted') ? 0 : a.num0('volume') * 100,
              onMoving: (x) => app(a, x),
              onChanged: (x) => app(a, x),
            ),
          if (v != null && apps.isEmpty)
            Text(
              v.str('why', 'Apps that play sound show up here.'),
              style: YfType.caption.copyWith(color: context.yf.inkSoft),
            ),
        ]),
        if (outputs.isNotEmpty || micMuted is bool)
          YfCard.rows([
            if (outputs.isNotEmpty)
              YfRow(
                icon: Ph.headphones,
                title: 'Play through',
                detail: output?.str('name') ?? 'Speakers on $name',
                trailing: outputs.length > 1
                    ? InlineButton(
                        label: 'Change',
                        onTap: () => unawaited(_pick(context, core, outputs)),
                      )
                    : const SizedBox.shrink(),
              ),
            if (micMuted is bool)
              YfSwitchRow(
                icon: Ph.microphoneSlash,
                title: 'Mute $name mic',
                value: micMuted,
                onChanged: (x) =>
                    unawaited(tryIt(context, () => core.ask('mixer.mic', {'muted': x}))),
              ),
          ]),
      ],
    );
  }
}

/// What plays on the computer, with its keys. Nothing is shown while nothing plays.
class PlayingCard extends ConsumerWidget {
  const PlayingCard({super.key, required this.name});

  final String name;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final p = context.yf;
    final v = ref.watch(topicProvider('playing'));
    if (v == null || v.str('title').isEmpty) return const SizedBox.shrink();
    final core = ref.watch(coreProvider);
    final plays = v.yes('playing');
    void press(MediaKey k) {
      core
        ..input(MediaInput(k))
        ..hint('playing', {'on': true});
    }

    final about = [v.str('artist'), v.str('app')].where((s) => s.isNotEmpty).join(', ');
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: YfSpace.blocks,
      children: [
        YfSection('Playing on ${name.length > 14 ? 'your PC' : name}'),
        YfCard(
          child: LayoutBuilder(
            builder: (context, box) {
              final text = Row(
                spacing: YfSpace.m,
                children: [
                  YfBadge(iconForApp(v.str('app')), size: 46),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          v.str('title'),
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: YfType.strong.copyWith(color: p.ink),
                        ),
                        if (about.isNotEmpty)
                          Text(
                            about,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: YfType.caption.copyWith(color: p.inkSoft),
                          ),
                      ],
                    ),
                  ),
                ],
              );
              final keys = Row(
                mainAxisSize: MainAxisSize.min,
                spacing: YfSpace.xs,
                children: [
                  YfIconButton(
                    icon: Ph.skipBack,
                    label: 'Previous',
                    onTap: () => press(MediaKey.prev),
                  ),
                  YfIconButton(
                    icon: plays ? Ph.pause : Ph.play,
                    label: plays ? 'Pause' : 'Play',
                    filled: true,
                    onTap: () {
                      ref.read(topicProvider('playing').notifier).show({'playing': !plays});
                      press(MediaKey.play);
                    },
                  ),
                  YfIconButton(
                    icon: Ph.skipForward,
                    label: 'Next',
                    onTap: () => press(MediaKey.next),
                  ),
                ],
              );
              if (box.maxWidth < MediaQuery.textScalerOf(context).scale(300)) {
                return Column(spacing: YfSpace.s, children: [text, keys]);
              }
              return Row(
                spacing: YfSpace.s,
                children: [
                  Expanded(child: text),
                  keys,
                ],
              );
            },
          ),
        ),
      ],
    );
  }
}
